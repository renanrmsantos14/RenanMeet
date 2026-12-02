//! Integrações com o sistema: seletor de arquivo, área de transferência e abrir com o computador.

use std::path::PathBuf;
use std::process::Command;

use anyhow::{anyhow, Result};
#[cfg(windows)]
use anyhow::bail;

/// Formatos que a importação aceita (o `meet-core` decodifica todos).
pub const AUDIO_EXTS: [&str; 8] = ["opus", "ogg", "wav", "m4a", "mp3", "flac", "aac", "mp4"];

pub fn is_audio(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| AUDIO_EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Seletor de arquivo com vários áudios de uma vez; vazio = cancelou.
pub fn pick_audio() -> Result<Vec<PathBuf>> {
    #[cfg(target_os = "linux")]
    let out = Command::new("zenity")
        .args(["--file-selection", "--multiple", "--separator=\n", "--title=Importar áudio", "--file-filter=Áudio | *.opus *.ogg *.wav *.m4a *.mp3 *.flac *.aac *.mp4"])
        .output()
        .map_err(|_| anyhow!("instale o zenity para escolher arquivos"))?;
    #[cfg(windows)]
    let out = hidden("powershell")
        .args(["-NoProfile", "-Command", "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Multiselect=$true; $d.Filter='Áudio|*.opus;*.ogg;*.wav;*.m4a;*.mp3;*.flac;*.aac;*.mp4'; if($d.ShowDialog() -eq 'OK'){$d.FileNames -join \"`n\"}"])
        .output()?;
    Ok(String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect())
}

pub fn copy_text(text: &str) -> Result<()> {
    arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(text.to_string()))
        .map_err(|e| anyhow!("copiar: {e}"))
}

#[cfg(target_os = "linux")]
fn autostart_file() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("autostart").join("renanmeet.desktop")
}

/// Programa de console (powershell, reg) sem abrir janela de terminal: o app não tem console próprio,
/// então sem esta flag o Windows cria um a cada chamada.
#[cfg(windows)]
fn hidden(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new(program);
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    c
}

#[cfg(windows)]
fn reg() -> Command {
    hidden("reg")
}

pub fn autostart_enabled() -> bool {
    #[cfg(target_os = "linux")]
    return autostart_file().exists();
    #[cfg(windows)]
    return reg().args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "RenanMeet"]).output().map(|o| o.status.success()).unwrap_or(false);
}

pub fn set_autostart(on: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    #[cfg(target_os = "linux")]
    {
        let f = autostart_file();
        if on {
            std::fs::create_dir_all(f.parent().unwrap())?;
            std::fs::write(&f, format!("[Desktop Entry]\nType=Application\nName=RenanMeet\nExec=\"{}\" --minimizado\nX-GNOME-Autostart-enabled=true\n", exe.display()))?;
        } else if f.exists() {
            std::fs::remove_file(f)?;
        }
    }
    #[cfg(windows)]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let st = if on {
            reg().args(["add", key, "/v", "RenanMeet", "/t", "REG_SZ", "/d", &format!("\"{}\" --minimizado", exe.display()), "/f"]).status()?
        } else {
            reg().args(["delete", key, "/v", "RenanMeet", "/f"]).status()?
        };
        if !st.success() {
            bail!("não consegui mexer na inicialização do Windows");
        }
    }
    Ok(())
}
