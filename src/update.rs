//! "Check for updates".
//! - On the PC with InfoBar's project folder: an update means the source there is newer
//!   than this exe. Installing runs install.ps1, which builds the new version, swaps it in
//!   and restarts InfoBar (about a minute; the old one keeps running until then).
//! - Everywhere else: asks GitHub for the latest release. Installing downloads its
//!   Setup.exe, checks its SHA-256 against the one GitHub publishes, and runs it silently;
//!   the installer closes InfoBar, updates it and starts it again.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The project folder this exe was built from.
pub const PROJECT: &str = env!("CARGO_MANIFEST_DIR");
/// Where releases are published.
const REPO: &str = "Gerrani/InfoBar";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The newer release found by the last check: (download URL, SHA-256 in hex, version).
static PENDING: std::sync::Mutex<Option<(String, String, String)>> = std::sync::Mutex::new(None);

fn has_project() -> bool {
    PathBuf::from(PROJECT).join("Cargo.toml").is_file()
}

/// "v1.2.3" -> (1, 2, 3)
fn version(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok());
    Some((it.next()??, it.next()??, it.next().flatten().unwrap_or(0)))
}

/// Ask GitHub for the latest release.
fn check_github() -> State {
    let agent = format!("InfoBar/{VERSION}");
    let path = format!("/repos/{REPO}/releases/latest");
    let r = match crate::net::get("api.github.com", &path, &agent, &["Accept: application/vnd.github+json".into()]) {
        Ok(r) => r,
        Err(e) => return State::Failed(e),
    };
    if r.status != 200 {
        return State::Failed(format!("GitHub answered {}", r.status));
    }
    let Ok(j) = serde_json::from_str::<serde_json::Value>(&r.body) else {
        return State::Failed("unexpected reply from GitHub".into());
    };
    let tag = j["tag_name"].as_str().unwrap_or("");
    let (Some(latest), Some(mine)) = (version(tag), version(VERSION)) else {
        return State::Failed("unexpected version on GitHub".into());
    };
    if latest <= mine {
        return State::UpToDate(format!("version {VERSION}"));
    }
    let asset = j["assets"].as_array().and_then(|a| {
        a.iter().find(|x| x["name"].as_str().is_some_and(|n| n.starts_with("InfoBar-Setup-") && n.ends_with(".exe")))
    });
    let Some(asset) = asset else {
        return State::Failed(format!("version {tag} has no installer"));
    };
    let url = asset["browser_download_url"].as_str().unwrap_or("").to_string();
    let sha = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or("").to_ascii_lowercase();
    if !url.starts_with("https://github.com/") || sha.len() != 64 {
        return State::Failed("the installer can't be checked, download it from GitHub".into());
    }
    let ver = tag.trim_start_matches('v').to_string();
    *PENDING.lock().unwrap() = Some((url, sha, ver.clone()));
    State::Available(format!("version {ver}"))
}

fn sha256_hex(data: &[u8]) -> Option<String> {
    use windows::Win32::Security::Cryptography::*;
    let mut out = [0u8; 32];
    let st = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) };
    st.is_ok().then(|| out.iter().map(|b| format!("{b:02x}")).collect())
}

/// Download the pending release, check it and run it silently (on a background thread).
fn install_github() -> State {
    let Some((url, sha, ver)) = PENDING.lock().unwrap().clone() else {
        return State::Failed("check for updates first".into());
    };
    std::thread::spawn(move || {
        let fail = |m: &str| {
            let _ = std::fs::write(std::env::temp_dir().join("InfoBar-update-error.txt"), m);
        };
        let path = url.trim_start_matches("https://github.com");
        let agent = format!("InfoBar/{VERSION}");
        let body = match crate::net::get_bytes("github.com", path, &agent, 64 << 20) {
            Ok((200, b)) => b,
            Ok((s, _)) => return fail(&format!("download failed: {s}")),
            Err(e) => return fail(&e),
        };
        if sha256_hex(&body).as_deref() != Some(sha.as_str()) {
            return fail("the download does not match GitHub's checksum; nothing was installed");
        }
        let file = std::env::temp_dir().join(format!("InfoBar-Setup-{ver}.exe"));
        if let Err(e) = std::fs::write(&file, &body) {
            return fail(&format!("could not save the installer: {e}"));
        }
        // the installer closes InfoBar, updates it (keeping the options chosen before)
        // and starts it again
        if let Err(e) = std::process::Command::new(&file).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]).spawn() {
            fail(&format!("could not start the installer: {e}"));
        }
    });
    State::Installing
}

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

/// Check for a newer version: the project folder if it is on this PC, else GitHub.
pub fn check() -> State {
    let root = PathBuf::from(PROJECT);
    if !has_project() {
        return check_github();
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

/// Install the update found by `check`. It restarts InfoBar when done.
pub fn install() -> State {
    if !has_project() {
        return install_github();
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(version("1.10"), Some((1, 10, 0)));
        assert!(version("v1.10.0") > version("v1.9.9"));
        assert_eq!(version("beta"), None);
    }

    /// Talks to GitHub: run with `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn github_latest_and_checksum() {
        let st = check_github();
        assert!(matches!(st, State::UpToDate(_) | State::Available(_)), "check failed");
        // download the latest installer and check it the way install_github does
        let agent = format!("InfoBar/{VERSION}");
        let r = crate::net::get("api.github.com", &format!("/repos/{REPO}/releases/latest"), &agent, &[]).unwrap();
        let j: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let a = &j["assets"][0];
        let url = a["browser_download_url"].as_str().unwrap();
        let sha = a["digest"].as_str().unwrap().strip_prefix("sha256:").unwrap();
        let (status, body) = crate::net::get_bytes("github.com", url.trim_start_matches("https://github.com"), &agent, 64 << 20).unwrap();
        assert_eq!(status, 200);
        assert_eq!(sha256_hex(&body).as_deref(), Some(sha));
        println!("ok: {} bytes, checksum matches", body.len());
    }
}
