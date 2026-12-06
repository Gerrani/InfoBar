//! "Check for updates": InfoBar is built from its project folder, so an update means the
//! source there is newer than this exe. Installing runs install.ps1, which builds the new
//! version, swaps it in and restarts InfoBar (about a minute; the old one keeps running until then).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The project folder this exe was built from.
pub const PROJECT: &str = env!("CARGO_MANIFEST_DIR");

#[derive(Clone, PartialEq)]
pub enum State {
    Idle,
    UpToDate(String),
    Available(String),
    Installing,
    Failed(String),
}

fn newest(dir: &Path, best: &mut Option<SystemTime>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            newest(&p, best);
        } else if let Ok(m) = e.metadata().and_then(|m| m.modified()) {
            if best.is_none_or(|b| m > b) {
                *best = Some(m);
            }
        }
    }
}

fn ago(t: SystemTime) -> String {
    let s = SystemTime::now().duration_since(t).map(|d| d.as_secs() as i64).unwrap_or(0);
    if s < 120 {
        "just now".into()
    } else {
        format!("{} ago", crate::util::fmt_dur(s))
    }
}

/// Compare the project's source files with this exe.
pub fn check() -> State {
    let root = PathBuf::from(PROJECT);
    if !root.join("Cargo.toml").is_file() {
        return State::Failed("project folder not found".into());
    }
    let mut src = None;
    newest(&root.join("src"), &mut src);
    for f in ["Cargo.toml", "Cargo.lock", "install.ps1"] {
        if let Ok(m) = std::fs::metadata(root.join(f)).and_then(|m| m.modified()) {
            if src.is_none_or(|b| m > b) {
                src = Some(m);
            }
        }
    }
    let exe = std::env::current_exe().ok().and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok());
    match (src, exe) {
        (Some(s), Some(e)) if s > e + std::time::Duration::from_secs(2) => State::Available(format!("changed {}", ago(s))),
        (_, Some(e)) => State::UpToDate(format!("built {}", ago(e))),
        _ => State::Failed("can't read file times".into()),
    }
}

/// Start install.ps1 in the background (hidden). It restarts InfoBar when done.
pub fn install() -> State {
    use std::os::windows::process::CommandExt;
    let root = PathBuf::from(PROJECT);
    let script = root.join("install.ps1");
    if !script.is_file() {
        return State::Failed("install.ps1 not found".into());
    }
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    match std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
        .arg(&script)
        .current_dir(&root)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    {
        Ok(_) => State::Installing,
        Err(e) => State::Failed(format!("could not start the installer: {e}")),
    }
}
