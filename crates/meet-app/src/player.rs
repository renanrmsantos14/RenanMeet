//! Player: o áudio vira PCM cru (16 kHz, mono, 16 bits) em disco e o sistema o toca a partir de qualquer ponto.
//! Nada fica na RAM: tocar de um ponto é abrir o arquivo no deslocamento certo.

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{anyhow, bail, Context, Result};
use meet_core::audio::decode::{stream_16k, Channel, PROC_RATE};

const BYTES_PER_SEC: u64 = PROC_RATE as u64 * 2;
/// Quanto precisa estar convertido para a interface liberar o play.
const READY_BYTES: u64 = 2 * BYTES_PER_SEC;
/// Folga convertida à frente do ponto pedido antes de começar (ou voltar) a tocar.
const AHEAD_SECS: f64 = 1.0;

/// Conversão de um áudio para PCM cru, compartilhada entre a thread que converte e o player.
pub struct Conversion {
    raw: PathBuf,
    /// bytes já gravados no arquivo cru
    bytes: AtomicU64,
    done: AtomicBool,
    cancelled: AtomicBool,
}

impl Conversion {
    pub fn new(raw: PathBuf) -> Arc<Self> {
        Arc::new(Self { raw, bytes: AtomicU64::new(0), done: AtomicBool::new(false), cancelled: AtomicBool::new(false) })
    }

    /// Para a conversão no próximo bloco e apaga o arquivo cru.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let _ = std::fs::remove_file(&self.raw);
    }

    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn done(&self) -> bool {
        self.done.load(Ordering::SeqCst)
    }

    fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::SeqCst)
    }

    fn secs(&self) -> f64 {
        self.bytes() as f64 / BYTES_PER_SEC as f64
    }

    /// Converte em blocos; chama `ready` uma vez, assim que os primeiros segundos estão no disco.
    /// Bloqueia até o fim (segundos numa reunião longa): roda fora da thread da interface.
    pub fn run(&self, audio: &Path, ready: impl FnOnce()) -> Result<()> {
        let res = self.write(audio, ready);
        // mesmo com erro: o que foi gravado é tudo o que há para tocar
        self.done.store(true, Ordering::SeqCst);
        if self.cancelled() {
            // no Windows o arquivo só sai depois de fechado aqui
            let _ = std::fs::remove_file(&self.raw);
        }
        res
    }

    fn write(&self, audio: &Path, ready: impl FnOnce()) -> Result<()> {
        let mut f = File::create(&self.raw).context("criar áudio temporário")?;
        let mut ready = Some(ready);
        let mut buf = Vec::new();
        stream_16k(audio, Channel::Mix, |pcm| {
            if self.cancelled() {
                bail!("conversão cancelada");
            }
            buf.clear();
            buf.extend(pcm.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()));
            f.write_all(&buf).context("gravar áudio temporário")?;
            let total = self.bytes.fetch_add(buf.len() as u64, Ordering::SeqCst) + buf.len() as u64;
            if total >= READY_BYTES {
                if let Some(r) = ready.take() {
                    r();
                }
            }
            Ok(())
        })?;
        if self.bytes() == 0 {
            bail!("o áudio da reunião está vazio");
        }
        if let Some(r) = ready.take() {
            r();
        }
        Ok(())
    }
}

struct Running {
    child: Sink,
    /// mesmo descritor entregue à saída de som (posição compartilhada): diz até onde ela leu
    file: File,
    from_byte: u64,
}

pub struct Player {
    conv: Option<Arc<Conversion>>,
    child: Option<Running>,
    /// quer tocar de `offset`, mas a conversão ainda não chegou lá
    waiting: bool,
    started: Instant,
    offset: f64,
    /// duração salva da reunião; vale até a conversão terminar
    hint: f64,
}

impl Player {
    pub fn new() -> Self {
        Self { conv: None, child: None, waiting: false, started: Instant::now(), offset: 0.0, hint: 0.0 }
    }

    /// Passa a tocar o arquivo cru de uma conversão (terminada ou em andamento).
    pub fn attach(&mut self, conv: Arc<Conversion>, duration_hint: f64) {
        self.unload();
        self.hint = duration_hint;
        self.conv = Some(conv);
    }

    pub fn unload(&mut self) {
        self.stop();
        if let Some(c) = self.conv.take() {
            c.cancel();
        }
        self.hint = 0.0;
        self.offset = 0.0;
    }

    pub fn duration(&self) -> f64 {
        match &self.conv {
            Some(c) if c.done() => c.secs(),
            Some(c) => self.hint.max(c.secs()),
            None => 0.0,
        }
    }

    /// Verdadeiro enquanto o usuário espera ouvir: tocando ou aguardando a conversão.
    pub fn playing(&self) -> bool {
        self.waiting || self.child.is_some()
    }

    pub fn waiting(&self) -> bool {
        self.waiting
    }

    pub fn position(&self) -> f64 {
        let run = if self.child.is_some() { self.started.elapsed().as_secs_f64() } else { 0.0 };
        (self.offset + run).min(self.duration())
    }

    /// Chamado periodicamente: percebe o fim da saída de som e começa a tocar o que estava esperando a conversão.
    pub fn pump(&mut self) -> Result<()> {
        if let Some(r) = self.child.as_mut() {
            let Some(ok) = r.child.finished() else { return Ok(()) };
            let (read, from) = (r.file.stream_position().unwrap_or(0) & !1, r.from_byte);
            self.child = None;
            let Some(c) = &self.conv else { return Ok(()) };
            if !ok {
                // falhou (sem servidor de som, saída caiu): para onde estava e avisa, em vez de pular ao fim
                self.offset = read.max(from) as f64 / BYTES_PER_SEC as f64;
                bail!("o áudio parou: a saída de som terminou com erro");
            }
            let more = !c.done() || read < c.bytes();
            if read > from && more {
                // alcançou o fim do que existia: continua dali quando houver mais
                self.offset = read as f64 / BYTES_PER_SEC as f64;
                self.waiting = true;
            } else {
                // acabou sozinho: volta ao fim
                self.offset = self.duration();
            }
        }
        if !self.waiting {
            return Ok(());
        }
        let Some(c) = self.conv.clone() else { return Ok(()) };
        let done = c.done();
        if done && self.offset >= c.secs() {
            self.waiting = false;
            self.offset = c.secs();
        } else if done || c.secs() >= self.offset + AHEAD_SECS {
            self.waiting = false;
            // arredonda: offset vindo de `read / BYTES_PER_SEC` volta ao mesmo byte (truncar repetia uma amostra)
            let from_byte = (self.offset * BYTES_PER_SEC as f64).round() as u64 & !1;
            let mut file = File::open(&c.raw)?;
            file.seek(SeekFrom::Start(from_byte))?;
            let child = Sink::spawn(file.try_clone()?)?;
            self.child = Some(Running { child, file, from_byte });
            self.started = Instant::now();
        }
        Ok(())
    }

    pub fn play_from(&mut self, secs: f64) -> Result<()> {
        if self.conv.is_none() {
            return Err(anyhow!("áudio não carregado"));
        }
        let dur = self.duration();
        self.stop();
        self.offset = if secs >= dur - 0.2 { 0.0 } else { secs.max(0.0) };
        self.waiting = true;
        self.pump()
    }

    pub fn pause(&mut self) {
        let p = self.position();
        self.stop();
        self.offset = p;
    }

    pub fn seek(&mut self, secs: f64) -> Result<()> {
        if self.playing() {
            self.play_from(secs)
        } else {
            self.offset = secs.clamp(0.0, self.duration());
            Ok(())
        }
    }

    fn stop(&mut self) {
        self.waiting = false;
        if let Some(mut r) = self.child.take() {
            r.child.stop();
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.unload();
    }
}

/// Linux: o `paplay` lê o PCM cru direto do arquivo.
#[cfg(target_os = "linux")]
struct Sink(std::process::Child);

#[cfg(target_os = "linux")]
impl Sink {
    fn spawn(f: File) -> Result<Self> {
        use std::process::{Command, Stdio};
        Command::new("paplay")
            .args(["--raw", "--rate=16000", "--channels=1", "--format=s16le"])
            .stdin(Stdio::from(f))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(Sink)
            .context("tocar o áudio (paplay não encontrado)")
    }

    /// `None` enquanto toca; `Some(ok)` quando terminou.
    fn finished(&mut self) -> Option<bool> {
        match self.0.try_wait() {
            Ok(None) => None,
            Ok(Some(s)) => Some(s.success()),
            Err(_) => Some(false),
        }
    }

    fn stop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Windows: saída padrão via WASAPI (cpal). Lê o arquivo até o fim do que existe, como o `paplay`.
#[cfg(windows)]
struct Sink {
    state: Arc<std::sync::atomic::AtomicU8>,
    thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(windows)]
const PLAYING: u8 = 0;
#[cfg(windows)]
const ENDED: u8 = 1;
#[cfg(windows)]
const FAILED: u8 = 2;
#[cfg(windows)]
const STOPPED: u8 = 3;

#[cfg(windows)]
impl Sink {
    fn spawn(f: File) -> Result<Self> {
        use std::sync::atomic::AtomicU8;
        let state = Arc::new(AtomicU8::new(PLAYING));
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let st = state.clone();
        // `cpal::Stream` não é Send: nasce e morre nesta thread
        let thread = std::thread::spawn(move || {
            let stream = match win_out::open(f, st.clone()) {
                Ok(s) => {
                    let _ = tx.send(Ok(()));
                    s
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            while st.load(Ordering::SeqCst) == PLAYING {
                std::thread::park_timeout(std::time::Duration::from_millis(50));
            }
            drop(stream);
        });
        rx.recv().map_err(|_| anyhow!("tocar o áudio: a saída de som não abriu"))??;
        Ok(Sink { state, thread: Some(thread) })
    }

    fn finished(&mut self) -> Option<bool> {
        match self.state.load(Ordering::SeqCst) {
            PLAYING => None,
            s => {
                self.join();
                Some(s == ENDED)
            }
        }
    }

    fn stop(&mut self) {
        let _ = self.state.compare_exchange(PLAYING, STOPPED, Ordering::SeqCst, Ordering::SeqCst);
        self.join();
    }

    fn join(&mut self) {
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}

#[cfg(windows)]
mod win_out {
    use super::{ENDED, FAILED, PLAYING, PROC_RATE};
    use anyhow::{anyhow, Context, Result};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{SampleFormat, Stream};
    use std::fs::File;
    use std::io::Read;
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::Arc;

    /// Lê o PCM cru de 16 kHz e entrega na taxa do dispositivo (interpolação linear: basta para voz).
    struct Feed {
        file: File,
        buf: Vec<u8>,
        src: Vec<f32>,
        carry: Option<u8>,
        idx: usize,
        frac: f64,
        step: f64,
        eof: bool,
    }

    impl Feed {
        fn refill(&mut self) {
            self.src.drain(..self.idx.min(self.src.len()));
            self.idx = 0;
            let n = match self.file.read(&mut self.buf) {
                Ok(0) | Err(_) => {
                    self.eof = true;
                    return;
                }
                Ok(n) => n,
            };
            let mut bytes: Vec<u8> = self.carry.take().into_iter().chain(self.buf[..n].iter().copied()).collect();
            if bytes.len() % 2 == 1 {
                self.carry = bytes.pop();
            }
            self.src.extend(bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0));
        }

        fn next(&mut self) -> Option<f32> {
            while self.idx + 1 >= self.src.len() && !self.eof {
                self.refill();
            }
            let a = *self.src.get(self.idx)?;
            let b = self.src.get(self.idx + 1).copied().unwrap_or(a);
            let v = a + (b - a) * self.frac as f32;
            self.frac += self.step;
            while self.frac >= 1.0 {
                self.frac -= 1.0;
                self.idx += 1;
            }
            Some(v)
        }

        /// Preenche um bloco intercalado; ao acabar o arquivo completa com silêncio e avisa.
        fn fill<T: Copy>(&mut self, out: &mut [T], channels: usize, conv: fn(f32) -> T, state: &AtomicU8) {
            for frame in out.chunks_mut(channels) {
                let v = match self.next() {
                    Some(v) => v,
                    None => {
                        let _ = state.compare_exchange(PLAYING, ENDED, Ordering::SeqCst, Ordering::SeqCst);
                        0.0
                    }
                };
                frame.fill(conv(v));
            }
        }
    }

    pub(super) fn open(file: File, state: Arc<AtomicU8>) -> Result<Stream> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or_else(|| anyhow!("nenhuma saída de som encontrada"))?;
        let cfg = device.default_output_config().context("ler a saída de som")?;
        let channels = cfg.channels() as usize;
        let mut feed = Feed {
            file,
            buf: vec![0; 3200],
            src: Vec::new(),
            carry: None,
            idx: 0,
            frac: 0.0,
            step: PROC_RATE as f64 / cfg.sample_rate().0 as f64,
            eof: false,
        };
        let sc: cpal::StreamConfig = cfg.clone().into();
        let err_state = state.clone();
        let err_fn = move |e| {
            eprintln!("erro na saída de som: {e}");
            let _ = err_state.compare_exchange(PLAYING, FAILED, Ordering::SeqCst, Ordering::SeqCst);
        };
        let stream = match cfg.sample_format() {
            SampleFormat::F32 => device.build_output_stream(
                &sc,
                move |d: &mut [f32], _| feed.fill(d, channels, |v| v, &state),
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_output_stream(
                &sc,
                move |d: &mut [i16], _| feed.fill(d, channels, |v| (v.clamp(-1.0, 1.0) * 32767.0) as i16, &state),
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_output_stream(
                &sc,
                move |d: &mut [u16], _| {
                    feed.fill(d, channels, |v| ((v.clamp(-1.0, 1.0) * 32767.0) as i32 + 32768) as u16, &state)
                },
                err_fn,
                None,
            ),
            other => return Err(anyhow!("formato da saída de som não suportado: {other:?}")),
        }
        .context("abrir a saída de som")?;
        stream.play().context("tocar na saída de som")?;
        Ok(stream)
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
struct Sink;

#[cfg(not(any(target_os = "linux", windows)))]
impl Sink {
    fn spawn(_f: File) -> Result<Self> {
        Err(anyhow!("reprodução ainda não implementada neste sistema"))
    }
    fn finished(&mut self) -> Option<bool> {
        Some(false)
    }
    fn stop(&mut self) {}
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    /// `paplay` de mentira que engole tudo na hora: sempre alcança o fim do que já foi convertido.
    /// O que ele recebeu, somando todas as vezes, tem de ser exatamente o arquivo, sem buraco nem repetição.
    #[test]
    fn alcancar_o_fim_da_conversao_nao_encerra_e_cancelar_apaga() {
        let dir = std::env::temp_dir().join(format!("rm-player-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("ouvido.raw");
        let fake = dir.join("paplay");
        std::fs::write(&fake, format!("#!/bin/sh\nexec cat >> '{}'\n", out.display())).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::env::set_var("PATH", format!("{}:{}", dir.display(), std::env::var("PATH").unwrap()));

        let raw = dir.join("play.raw");
        let conv = Conversion::new(raw.clone());
        let mut file = File::create(&raw).unwrap();
        let mut add = |secs: u64, v: u8| {
            file.write_all(&vec![v; (secs * BYTES_PER_SEC) as usize]).unwrap();
            conv.bytes.fetch_add(secs * BYTES_PER_SEC, Ordering::SeqCst);
        };
        let settle = |p: &mut Player| {
            for _ in 0..500 {
                p.pump().unwrap();
                if p.child.is_none() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("paplay não terminou");
        };
        let mut p = Player::new();
        p.attach(conv.clone(), 10.0);

        add(3, 1);
        p.play_from(0.0).unwrap();
        settle(&mut p);
        assert!(p.playing() && p.waiting(), "não pode marcar que acabou");
        assert_eq!(p.position(), 3.0);

        // ponto ainda não convertido: espera, sem abrir o paplay
        p.play_from(5.0).unwrap();
        assert!(p.waiting() && p.child.is_none());
        add(2, 2);
        p.pump().unwrap();
        assert!(p.waiting(), "ainda sem folga à frente do ponto");
        add(2, 3);
        p.pump().unwrap();
        assert!(!p.waiting());
        settle(&mut p);
        add(1, 4);
        conv.done.store(true, Ordering::SeqCst);
        settle(&mut p);
        assert!(!p.playing());
        assert_eq!(p.position(), 8.0);

        let all = std::fs::read(&raw).unwrap();
        let sec = BYTES_PER_SEC as usize;
        let expected = [&all[..3 * sec], &all[5 * sec..]].concat();
        assert!(std::fs::read(&out).unwrap() == expected);

        p.unload();
        assert!(conv.cancelled() && !raw.exists());
        // conversão cancelada antes de rodar não deixa arquivo para trás
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../meet-core/tests/fixtures/tom-440hz-2s.m4a");
        assert!(conv.run(&fixture, || panic!("cancelada não avisa")).is_err());
        assert!(!raw.exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
