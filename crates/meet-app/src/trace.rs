//! Medidor da abertura: grava em `<pasta de dados>/abertura.log` (sobrescrito a cada abertura) o tempo de cada
//! etapa, cada ação recebida da interface (clique, tecla) e os atrasos do timer da interface nos primeiros 60 s.
//! Serve para achar travamentos que só acontecem na máquina do usuário.

use std::fs::File;
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(60);

static START: OnceLock<Instant> = OnceLock::new();
static FILE: Mutex<Option<File>> = Mutex::new(None);

pub fn start() {
    START.get_or_init(Instant::now);
    let path = meet_core::paths::data_dir().join("abertura.log");
    if let Ok(mut f) = File::create(path) {
        let _ = writeln!(f, "RenanMeet {} · {}", env!("CARGO_PKG_VERSION"), env!("RM_STAMP"));
        *FILE.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }
}

/// Ainda dentro da janela de medição?
pub fn on() -> bool {
    START.get().map(|s| s.elapsed() < WINDOW).unwrap_or(false)
}

pub fn mark(what: impl std::fmt::Display) {
    let Some(s) = START.get() else { return };
    let t = s.elapsed();
    if t >= WINDOW {
        return;
    }
    if let Some(f) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let _ = writeln!(f, "{:>9.1} ms  {what}", t.as_secs_f64() * 1000.0);
    }
}

/// Marca o fim de uma etapa com a duração dela.
pub fn step(what: &str, since: Instant) {
    mark(format_args!("{what} ({:.1} ms)", since.elapsed().as_secs_f64() * 1000.0));
}
