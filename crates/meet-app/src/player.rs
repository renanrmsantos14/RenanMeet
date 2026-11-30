//! Player: o áudio vira PCM cru (16 kHz, mono, 16 bits) em disco e o sistema o toca a partir de qualquer ponto.
//! Nada fica na RAM: tocar de um ponto é abrir o arquivo no deslocamento certo.

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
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
    child: Child,
    /// mesmo descritor entregue ao `paplay` (posição compartilhada): diz até onde ele leu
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

    /// Chamado periodicamente: percebe o fim do `paplay` e começa a tocar o que estava esperando a conversão.
    pub fn pump(&mut self) -> Result<()> {
        if let Some(r) = self.child.as_mut() {
            let status = match r.child.try_wait() {
                Ok(None) => return Ok(()),
                s => s.ok().flatten(),
            };
            let (read, from) = (r.file.stream_position().unwrap_or(0) & !1, r.from_byte);
            self.child = None;
            let Some(c) = &self.conv else { return Ok(()) };
            if !status.is_some_and(|s| s.success()) {
                // falhou (sem servidor de som, paplay caiu): para onde estava e avisa, em vez de pular ao fim
                self.offset = read.max(from) as f64 / BYTES_PER_SEC as f64;
                bail!("o áudio parou: o paplay terminou com erro");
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
            let child = spawn_player(file.try_clone()?)?;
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
            let _ = r.child.kill();
            let _ = r.child.wait();
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.unload();
    }
}

#[cfg(target_os = "linux")]
fn spawn_player(f: File) -> Result<Child> {
    Command::new("paplay")
        .args(["--raw", "--rate=16000", "--channels=1", "--format=s16le"])
        .stdin(Stdio::from(f))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("tocar o áudio (paplay não encontrado)")
}

#[cfg(not(target_os = "linux"))]
fn spawn_player(_f: File) -> Result<Child> {
    Err(anyhow!("reprodução ainda não implementada neste sistema"))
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
