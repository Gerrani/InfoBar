//! Memory helpers: which apps use the most memory, closing an app politely,
//! and "Free up memory" (trim idle memory from background apps).

use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::core::BOOL;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// One app (all its processes together), e.g. every chrome.exe.
#[derive(Clone, Debug)]
pub struct AppMem {
    /// Display name, e.g. "Chrome".
    pub name: String,
    /// Executable name, e.g. "chrome.exe" (the id used to close it).
    pub exe: String,
    /// Private working set in bytes (the "Memory" column in Task Manager).
    pub bytes: u64,
    /// True if it has a window we can ask to close.
    pub closable: bool,
}

/// Windows parts that must never be closed or trimmed from here.
const SYSTEM: &[&str] = &[
    "system", "registry", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "svchost.exe",
    "dwm.exe", "explorer.exe", "fontdrvhost.exe", "memory compression", "infobar.exe", "sihost.exe", "ctfmon.exe",
    "searchhost.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe", "textinputhost.exe", "taskmgr.exe",
];

/// Helper processes shared by other apps: shown, but never offered a Close button.
const HELPERS: &[&str] = &["msedgewebview2.exe", "runtimebroker.exe", "applicationframehost.exe", "conhost.exe"];

fn processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                out.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// Process ids that own a visible top-level window.
fn window_pids() -> std::collections::HashSet<u32> {
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(h).as_bool() && GetWindow(h, GW_OWNER).is_err() {
                let mut pid = 0u32;
                GetWindowThreadProcessId(h, Some(&mut pid));
                (*(lp.0 as *mut std::collections::HashSet<u32>)).insert(pid);
            }
        }
        TRUE
    }
    let mut set = std::collections::HashSet::new();
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut set as *mut _ as isize));
    }
    set
}

fn pretty(exe: &str) -> String {
    let base = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(exe);
    let known = [("msedge", "Edge"), ("chrome", "Chrome"), ("firefox", "Firefox"), ("code", "VS Code"), ("msedgewebview2", "Edge WebView"), ("whatsapp", "WhatsApp"), ("whatsapp.root", "WhatsApp"), ("claude", "Claude"), ("codex", "Codex")];
    if let Some((_, n)) = known.iter().find(|(k, _)| base.eq_ignore_ascii_case(k)) {
        return n.to_string();
    }
    let mut c = base.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// The `n` apps using the most memory (Windows parts left out).
pub fn top_apps(n: usize) -> Vec<AppMem> {
    let wins = window_pids();
    let mut by: HashMap<String, (u64, bool)> = HashMap::new();
    for (pid, exe) in processes() {
        let low = exe.to_ascii_lowercase();
        if pid == 0 || SYSTEM.contains(&low.as_str()) {
            continue;
        }
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
            let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
            let ok = GetProcessMemoryInfo(h, &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32).is_ok();
            let _ = CloseHandle(h);
            if ok {
                // WebView parts belong to other apps: closing them would break those apps.
                let can_close = wins.contains(&pid) && !HELPERS.contains(&low.as_str());
                let e = by.entry(low).or_default();
                e.0 += m.PrivateWorkingSetSize as u64;
                e.1 |= can_close;
            }
        }
    }
    let mut v: Vec<AppMem> = by.into_iter().map(|(exe, (bytes, closable))| AppMem { name: pretty(&exe), exe, bytes, closable }).collect();
    v.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    v.truncate(n);
    v
}

/// Ask every window of this app to close, like clicking its X (the app can still ask to save).
pub fn close_app(exe: &str) -> usize {
    let pids: std::collections::HashSet<u32> = processes().into_iter().filter(|(_, e)| e.eq_ignore_ascii_case(exe)).map(|(p, _)| p).collect();
    let low = exe.to_ascii_lowercase();
    if pids.is_empty() || SYSTEM.contains(&low.as_str()) || HELPERS.contains(&low.as_str()) {
        return 0;
    }
    struct Ctx {
        pids: std::collections::HashSet<u32>,
        n: usize,
    }
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        unsafe {
            let c = &mut *(lp.0 as *mut Ctx);
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if c.pids.contains(&pid) && IsWindowVisible(h).as_bool() && GetWindow(h, GW_OWNER).is_err() {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                c.n += 1;
            }
        }
        TRUE
    }
    let mut c = Ctx { pids, n: 0 };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut c as *mut _ as isize));
    }
    c.n
}

fn avail() -> u64 {
    unsafe {
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if GlobalMemoryStatusEx(&mut m).is_ok() { m.ullAvailPhys } else { 0 }
    }
}

/// Trim idle memory from background apps (not the one you're using, not Windows parts).
/// Returns how many bytes became available.
pub fn free_memory() -> u64 {
    let before = avail();
    let fg = unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        pid
    };
    for (pid, exe) in processes() {
        if pid == 0 || pid == fg || SYSTEM.contains(&exe.to_ascii_lowercase().as_str()) {
            continue;
        }
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let _ = EmptyWorkingSet(h);
                let _ = CloseHandle(h);
            }
        }
    }
    // Windows takes a moment to hand the memory back: keep the best reading over ~2 s.
    let mut best = 0;
    for _ in 0..8 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        best = best.max(avail().saturating_sub(before));
    }
    best
}
