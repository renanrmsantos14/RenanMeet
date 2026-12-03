//! Popup animado enquanto o RenanMeet se atualiza (padrão do RenanDock: uma janela própria em outro processo).
//!
//! Ao clicar em "Atualizar", o app grava o andamento em [`state_path`], abre uma cópia de si mesmo com [`ARG`] e esconde a
//! própria janela. A cópia toca `assets/splash.webp` (gerado por tools/splash/make_splash.py: 960x600, 30 quadros/s, em laço)
//! e escreve embaixo o que o arquivo diz. O popup fecha quando o arquivo some: a versão nova o apaga ao abrir a janela, e o
//! app antigo o apaga se a atualização falhar. Sem mudança no arquivo por 2 min, ou com um clique, fecha também.
//!
//! A cópia vai para uma pasta temporária: o executável instalado é trocado durante a atualização, e no Windows o `.old` em
//! uso não poderia ser apagado pela versão nova.
//!
//! Os quadros são decodificados um a um numa thread, no próprio ritmo: a janela guarda um quadro por vez, nunca a animação toda.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use meet_core::paths::data_dir;
use slint::{ComponentHandle, Image, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};

use crate::UpdateSplash;

pub const ARG: &str = "--update-splash";
const ANIMATION: &[u8] = include_bytes!("../assets/splash.webp");
const GIVE_UP: Duration = Duration::from_secs(120);

/// Arquivo do andamento: 1ª linha o texto, 2ª a fração baixada (0..1) ou vazia.
pub fn state_path() -> PathBuf {
    data_dir().join("atualizando.txt")
}

/// Grava o andamento que o popup mostra.
pub fn set_state(status: &str, progress: Option<f32>) {
    let p = progress.map(|f| format!("{f:.3}")).unwrap_or_default();
    let _ = std::fs::write(state_path(), format!("{status}\n{p}\n"));
}

/// Fecha o popup (a versão nova abriu ou a atualização falhou).
pub fn clear() {
    let _ = std::fs::remove_file(state_path());
}

fn parse_state(s: &str) -> (String, f32) {
    let mut l = s.lines();
    let status = l.next().unwrap_or("").trim().to_string();
    let progress = l.next().and_then(|p| p.trim().parse::<f32>().ok()).unwrap_or(-1.0);
    (status, progress)
}

/// Abre o popup numa cópia deste executável. `None` se não deu: a atualização segue sem ele.
pub fn launch() -> Option<std::process::Child> {
    let me = std::env::current_exe().ok()?;
    let dir = std::env::temp_dir().join("renanmeet-atualizacao");
    std::fs::create_dir_all(&dir).ok()?;
    let copy = dir.join(me.file_name()?);
    std::fs::copy(&me, &copy).ok()?;
    std::process::Command::new(&copy).arg(ARG).arg(format!("--estado={}", state_path().display())).current_dir(&dir).spawn().ok()
}

/// O arquivo do andamento passado por `--estado=` (o da pasta de dados, se faltar).
fn state_from_args(args: &[String]) -> PathBuf {
    args.iter().find_map(|a| a.strip_prefix("--estado=")).filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(state_path)
}

/// Mostra o popup até o arquivo do andamento sumir.
pub fn run(args: &[String]) -> Result<()> {
    let state = state_from_args(args);
    let ui = UpdateSplash::new()?;
    ui.on_dismiss(|| {
        let _ = slint::quit_event_loop();
    });
    let stop = Arc::new(AtomicBool::new(false));
    let (weak, stop2) = (ui.as_weak(), stop.clone());
    std::thread::Builder::new().name("rm-splash".into()).spawn(move || play(&stop2, |frame, tick| {
        weak.upgrade_in_event_loop(move |ui| {
            ui.set_frame(frame.image());
            ui.set_tick(tick);
        })
        .is_ok()
    }))?;

    let (weak, mut last, mut changed, mut closing) = (ui.as_weak(), String::new(), Instant::now(), false);
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(150), move || {
        let Some(ui) = weak.upgrade() else { return };
        if closing {
            return;
        }
        match std::fs::read_to_string(&state) {
            Ok(s) if s != last => {
                let (status, progress) = parse_state(&s);
                if !status.is_empty() {
                    ui.set_status(status.into());
                }
                ui.set_progress(progress);
                last = s;
                changed = Instant::now();
            }
            Ok(_) if changed.elapsed() > GIVE_UP || stale(&state) => {
                let _ = slint::quit_event_loop();
            }
            Ok(_) => {}
            // sumiu: um instante para a janela nova se desenhar antes de este sair
            Err(_) => {
                closing = true;
                slint::Timer::single_shot(Duration::from_millis(400), || {
                    let _ = slint::quit_event_loop();
                });
            }
        }
    });
    ui.show()?;
    // a janela nativa só existe depois que o laço de eventos começa
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(30), move || {
        if let Some(ui) = weak.upgrade() {
            center(&ui);
        }
    });
    slint::run_event_loop_until_quit()?;
    stop.store(true, Ordering::Relaxed);
    Ok(())
}

/// Arquivo esquecido por uma atualização interrompida (o app caiu): não segura o popup.
fn stale(p: &Path) -> bool {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|d| d > GIVE_UP)
}

fn center(ui: &UpdateSplash) {
    use slint::winit_030::winit::dpi::PhysicalPosition;
    use slint::winit_030::WinitWindowAccessor;
    ui.window().with_winit_window(|w| {
        let (Some(m), size) = (w.current_monitor().or_else(|| w.primary_monitor()), w.outer_size()) else { return };
        let (mp, ms) = (m.position(), m.size());
        w.set_outer_position(PhysicalPosition::new(mp.x + (ms.width as i32 - size.width as i32) / 2, mp.y + (ms.height as i32 - size.height as i32) / 2));
    });
}

/// Um quadro já decodificado (pode atravessar threads; a `Image` do Slint não pode).
enum Frame {
    Rgb(SharedPixelBuffer<Rgb8Pixel>),
    Rgba(SharedPixelBuffer<Rgba8Pixel>),
}

impl Frame {
    fn image(self) -> Image {
        match self {
            Frame::Rgb(b) => Image::from_rgb8(b),
            Frame::Rgba(b) => Image::from_rgba8(b),
        }
    }
}

/// Toca a animação em laço nesta thread: cada quadro vai para `send` na hora certa. Para quando `stop` liga ou `send` diz
/// que a janela acabou.
fn play(stop: &AtomicBool, send: impl Fn(Frame, i32) -> bool) {
    let mut tick = 0i32;
    while !stop.load(Ordering::Relaxed) {
        let Ok(mut dec) = image_webp::WebPDecoder::new(std::io::Cursor::new(ANIMATION)) else { return };
        let ((w, h), alpha) = (dec.dimensions(), dec.has_alpha());
        let Some(len) = dec.output_buffer_size() else { return };
        let mut due = Instant::now();
        for _ in 0..dec.num_frames().max(1) {
            let mut buf = vec![0u8; len];
            let Ok(ms) = (if dec.is_animated() { dec.read_frame(&mut buf) } else { dec.read_image(&mut buf).map(|_| 1000) }) else { return };
            let frame = if alpha {
                Frame::Rgba(SharedPixelBuffer::clone_from_slice(&buf, w, h))
            } else {
                Frame::Rgb(SharedPixelBuffer::clone_from_slice(&buf, w, h))
            };
            let now = Instant::now();
            if due > now {
                std::thread::sleep(due - now);
            }
            if stop.load(Ordering::Relaxed) || !send(frame, tick) {
                return;
            }
            tick = tick.wrapping_add(1);
            due += Duration::from_millis(u64::from(ms).max(15));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_o_andamento_gravado() {
        assert_eq!(parse_state("Baixando · 42%\n0.420\n"), ("Baixando · 42%".into(), 0.42));
        assert_eq!(parse_state("Abrindo\n\n"), ("Abrindo".into(), -1.0));
        assert_eq!(parse_state(""), (String::new(), -1.0));
        let args = ["x", ARG, "--estado=/tmp/a.txt"].map(String::from);
        assert_eq!(state_from_args(&args), PathBuf::from("/tmp/a.txt"));
    }

    /// A animação embutida decodifica: 960x600 (2x da janela), ~30 quadros/s, pelo menos 2 s, leve.
    #[test]
    fn animacao_decodifica() {
        let dec = image_webp::WebPDecoder::new(std::io::Cursor::new(ANIMATION)).unwrap();
        assert_eq!(dec.dimensions(), (960, 600));
        assert!(dec.num_frames() >= 60, "{} quadros", dec.num_frames());
        assert!(ANIMATION.len() < 2 * 1024 * 1024, "{} bytes", ANIMATION.len());
        let stop = AtomicBool::new(false);
        let (n, ms) = (std::cell::Cell::new(0), Instant::now());
        play(&stop, |_, _| {
            n.set(n.get() + 1);
            n.get() < 10
        });
        assert_eq!(n.get(), 10);
        let per = ms.elapsed().as_millis() / 9;
        assert!((25..=60).contains(&per), "{per} ms por quadro");
    }
}
