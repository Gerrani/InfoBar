//! InfoBar: a tiny, fast system + AI-usage monitor that lives on the Windows taskbar.

#![windows_subsystem = "windows"]

mod battery;
mod config;
mod gfx;
mod icons;
mod logo;
mod net;
mod power;
mod procs;
mod sensors;
mod sensorshm;
mod settings;
mod ui;
mod update;
mod usage;
mod util;

use std::cell::RefCell;
use std::sync::Arc;
use std::time::SystemTime;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use config::Config;
use gfx::{Gfx, Surface};
use sensors::{Sensors, Snapshot};
use ui::{Ctx, Hist};
use usage::Shared;
use util::{now_unix, wide};

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_APP_USAGE: u32 = WM_APP + 1;
const WM_APP_FOREGROUND: u32 = WM_APP + 2;
const WM_APP_MENU: u32 = WM_APP + 3;
const WM_APP_SETTINGS: u32 = WM_APP + 4;
/// "Free up memory" finished; wParam = bytes freed.
const WM_APP_FREED: u32 = WM_APP + 5;

const T_TICK: usize = 1;
const T_POPUP: usize = 2;
const T_FADE: usize = 3;
const T_SHOW: usize = 4;
/// Frames of the animated CPU brain.
const T_ANIM: usize = 5;

const MENU_SETTINGS: usize = 1;
const MENU_FOLDER: usize = 2;
const MENU_RELOAD: usize = 3;
const MENU_STARTUP: usize = 4;
const MENU_EXIT: usize = 5;
const MENU_UPDATE: usize = 6;
const MENU_MODE: usize = 100;
const MENU_PLAN: usize = 200;

/// One strip on the taskbar. InfoBar has two: left (index 0) and right (index 1, next to the tray).
struct BarWin {
    hwnd: HWND,
    surf: Surface,
    rect: RECT,
    hits: Vec<(String, [f32; 4])>,
    key: String,
    shown: bool,
    /// The CPU brain on this bar (for animation frames), and the bar's background.
    brain: Option<ui::Brain>,
    bg: (gfx::Color, f32, f32, f32),
    /// A small surface of its own for the brain's frames (made on first use).
    brain_surf: Option<Surface>,
}

struct App {
    cfg: Config,
    cfg_mtime: Option<SystemTime>,
    cfg_error: Option<String>,
    gfx: Gfx,
    /// Owns the timers; same as bars[0].hwnd.
    bar: HWND,
    bars: [BarWin; 2],
    /// Which bar the popup was opened from.
    popup_from: usize,
    popup: HWND,
    pop_surf: Surface,
    sensors: Sensors,
    snap: Snapshot,
    hist: Hist,
    usage: Arc<Shared>,
    usage_thread: std::thread::Thread,
    dark: bool,
    taskbar: RECT,
    monitor: RECT,
    hidden: bool,
    popup_on: bool,
    pinned: bool,
    fade: u8,
    tracking: bool,
    /// Last seen power source (true = plugged in), to detect plug / unplug.
    last_ac: Option<bool>,
    popup_hits: Vec<(String, [f32; 4])>,
    /// Pop-up area under the mouse (for chart details).
    pop_hover: Option<String>,
    /// Since when the bar should hide (full-screen app or hidden taskbar), to ignore brief flashes.
    hide_since: Option<std::time::Instant>,
    /// The settings window, while it is open.
    settings: Option<SetWin>,
    /// Apps using the most memory (refreshed only while the pop-up is open).
    apps: Vec<procs::AppMem>,
    apps_at: Option<std::time::Instant>,
    /// "Free up memory" status line.
    boost: Option<String>,
    boosting: bool,
    /// App waiting for a second click on Close (and when the first click was).
    confirm: Option<(String, std::time::Instant)>,
    /// The pop-up's "All sensors" card is open.
    sensors_open: bool,
    /// AI cards' chart in the pop-up: 0 day, 1 week, 2 month.
    chart: u8,
    /// "Brain time" of the animated CPU icon, and when it last moved.
    anim_t: f32,
    anim_last: Option<std::time::Instant>,
}

struct SetWin {
    hwnd: HWND,
    surf: Surface,
    st: settings::State,
    hits: Vec<(String, [f32; 4])>,
    tracking: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` with the app state. Re-entrant calls (e.g. from a modal menu loop) are skipped.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn main() {
    if std::env::args().any(|a| a == "--probe") {
        probe();
        return;
    }
    unsafe {
        // one instance only
        let _m = CreateMutexW(None, true, w!("InfoBar.SingleInstance.v1"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // already running: `infobar.exe --settings` opens that copy's settings window
            if std::env::args().any(|a| a == "--settings") {
                if let Ok(h) = FindWindowW(w!("InfoBarBar"), w!("InfoBar")) {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                    let _ = PostMessageW(Some(h), WM_APP_SETTINGS, WPARAM(0), LPARAM(0));
                }
            }
            return;
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if let Err(e) = run() {
        let msg = wide(&format!("InfoBar could not start:\n{e}"));
        unsafe { MessageBoxW(None, PCWSTR(msg.as_ptr()), w!("InfoBar"), MB_ICONERROR) };
    }
}

fn run() -> Result<()> {
    let (cfg, cfg_error) = match config::load() {
        Ok(c) => (c, None),
        Err(e) => (Config::default(), Some(e)),
    };
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        for (name, proc_) in [
            (w!("InfoBarBar"), Some(bar_proc as _)),
            (w!("InfoBarPopup"), Some(popup_proc as _)),
            (w!("InfoBarSettings"), Some(settings_proc as _)),
        ] {
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: proc_,
                hInstance: hinst,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: name,
                ..Default::default()
            };
            RegisterClassExW(&wc);
        }
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let bar = CreateWindowExW(ex, w!("InfoBarBar"), w!("InfoBar"), WS_POPUP, 0, 0, 1, 1, None, None, Some(hinst), None)?;
        let bar_right = CreateWindowExW(ex, w!("InfoBarBar"), w!("InfoBar Right"), WS_POPUP, 0, 0, 1, 1, None, None, Some(hinst), None)?;
        let popup = CreateWindowExW(ex, w!("InfoBarPopup"), w!("InfoBar Overview"), WS_POPUP, 0, 0, 1, 1, None, None, Some(hinst), None)?;

        let gfx = Gfx::new()?;
        let new_bar = |hwnd: HWND| -> Result<BarWin> {
            Ok(BarWin { hwnd, surf: Surface::new(&gfx)?, rect: RECT::default(), hits: Vec::new(), key: String::new(), shown: false, brain: None, bg: (util::rgba(0, 0, 0, 0.0), 0.0, 0.0, 0.0), brain_surf: None })
        };
        let bars = [new_bar(bar)?, new_bar(bar_right)?];
        let pop_surf = Surface::new(&gfx)?;
        let mut sensors = Sensors::new();
        let snap = sensors.sample(true);

        let bar_raw = bar.0 as isize;
        let (shared, thread) = usage::start(cfg.claude.clone(), cfg.codex.clone(), move || {
            let _ = PostMessageW(Some(HWND(bar_raw as *mut _)), WM_APP_USAGE, WPARAM(0), LPARAM(0));
        });

        let app = App {
            hist: Hist::new(cfg.popup.history_seconds.max(10) as usize * 1000 / cfg.bar.refresh_ms.max(250) as usize),
            cfg_mtime: config::mtime(),
            cfg,
            cfg_error,
            gfx,
            bar,
            bars,
            popup_from: 0,
            popup,
            pop_surf,
            sensors,
            snap,
            usage: shared,
            usage_thread: thread,
            dark: system_dark(),
            taskbar: RECT::default(),
            monitor: RECT::default(),
            hidden: true,
            popup_on: false,
            pinned: false,
            fade: 0,
            tracking: false,
            last_ac: None,
            popup_hits: Vec::new(),
            pop_hover: None,
            hide_since: None,
            settings: None,
            apps: Vec::new(),
            apps_at: None,
            boost: None,
            boosting: false,
            confirm: None,
            sensors_open: false,
            chart: 0,
            anim_t: 0.0,
            anim_last: None,
        };
        let refresh = app.cfg.bar.refresh_ms.max(250);
        APP.with(|a| *a.borrow_mut() = Some(app));

        // Windows may batch our timer with others (up to 10% late) to save power.
        SetCoalescableTimer(Some(bar), T_TICK, refresh, None, refresh / 10);
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT);
        with_app(|a| a.tick(false));
        if std::env::args().any(|a| a == "--settings") {
            with_app(|a| a.open_settings());
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    if let Some(bar) = with_app(|a| a.bar) {
        unsafe {
            let _ = PostMessageW(Some(bar), WM_APP_FOREGROUND, WPARAM(0), LPARAM(0));
        }
    }
}

impl App {
    fn ctx(&self) -> (Snapshot, usage::UsageData) {
        (self.snap.clone(), self.usage.data.lock().map(|d| d.clone()).unwrap_or_default())
    }

    /// Called every refresh_ms: sample sensors, follow the taskbar, redraw if anything changed.
    fn tick(&mut self, sample: bool) {
        if sample {
            self.sensors.want_battery = self.popup_on || self.cfg.items.iter().any(|i| i.kind == "power_draw");
            self.snap = self.sensors.sample(false);
            self.hist.push(&self.snap);
            self.snap.power = power::current_mode();
            self.check_config();
            self.auto_power();
        }
        self.locate();
        self.draw_bar(false);
        self.anim_timer();
        if self.popup_on {
            self.refresh_apps(false);
            if self.confirm.as_ref().is_some_and(|c| c.1.elapsed().as_secs() >= 4) {
                self.confirm = None;
            }
            self.draw_popup();
        }
    }

    /// Re-read the top memory apps, at most every 3 s and only if the pop-up shows Memory.
    fn refresh_apps(&mut self, now: bool) {
        if !self.cfg.popup.sections.iter().any(|s| s == "memory") {
            return;
        }
        if now || self.apps_at.is_none_or(|t| t.elapsed().as_millis() >= 3000) {
            self.apps = procs::top_apps(5);
            self.apps_at = Some(std::time::Instant::now());
        }
    }

    /// A click in the pop-up's Memory section.
    fn memory_click(&mut self, id: &str) {
        if id == "boost" {
            if self.boosting {
                return;
            }
            self.boosting = true;
            self.boost = None;
            let bar = self.bar.0 as isize;
            std::thread::spawn(move || {
                let freed = procs::free_memory();
                unsafe {
                    let _ = PostMessageW(Some(HWND(bar as *mut _)), WM_APP_FREED, WPARAM(freed as usize), LPARAM(0));
                }
            });
        } else if let Some(exe) = id.strip_prefix("close:") {
            // First click asks "Sure?", the second (within 4 s) closes it.
            if self.confirm.as_ref().is_some_and(|c| c.0 == exe) {
                self.confirm = None;
                let name = self.apps.iter().find(|a| a.exe == exe).map(|a| a.name.clone()).unwrap_or_else(|| exe.to_string());
                let n = procs::close_app(exe);
                self.boost = Some(if n > 0 { format!("Asked {name} to close") } else { format!("{name} has no window to close") });
                self.apps.retain(|a| a.exe != exe || n == 0);
                self.apps_at = Some(std::time::Instant::now()); // re-read in 3 s, after it has closed
            } else {
                self.confirm = Some((exe.to_string(), std::time::Instant::now()));
            }
        }
        self.draw_popup();
    }

    /// The CPU brain moves when it is on the bar with 3D / flat icons and animation is on.
    fn anim_on(&self) -> bool {
        self.cfg.bar.animate_cpu
            && self.cfg.bar.icon_style != "classic"
            && self.cfg.items.iter().any(|i| i.kind == "cpu" && i.style != "ring" && !i.join)
    }

    /// Start, re-pace or stop the brain's frames (4 a second when idle, 8 when busy).
    fn anim_timer(&mut self) {
        unsafe {
            if self.anim_on() && !self.hidden {
                let f = (self.snap.cpu as f32 / 100.0).clamp(0.0, 1.0);
                let ms = (250.0 - 125.0 * f) as u32;
                SetCoalescableTimer(Some(self.bar), T_ANIM, ms, None, 0);
            } else {
                let _ = KillTimer(Some(self.bar), T_ANIM);
                self.anim_last = None;
            }
        }
    }

    /// One frame of the brain: move its time on (faster when busy) and redraw its bar.
    fn anim_frame(&mut self) {
        if !self.anim_on() || self.hidden {
            self.anim_timer();
            return;
        }
        let now = std::time::Instant::now();
        let dt = self.anim_last.map_or(0.0, |l| (now - l).as_secs_f32().min(0.5));
        self.anim_last = Some(now);
        let f = (self.snap.cpu as f32 / 100.0).clamp(0.0, 1.0);
        // wraps after a while; nothing visible jumps much at that point
        self.anim_t = (self.anim_t + dt * (0.3 + 1.7 * f)) % 10_000.0;
        let style = self.cfg.bar.icon_style.clone();
        for side in 0..2 {
            if !self.cfg.items.iter().any(|i| i.kind == "cpu" && (i.side.as_deref() == Some("right")) == (side == 1)) {
                continue;
            }
            // redraw only the brain's spot on the last picture of the bar
            let b = &mut self.bars[side];
            let done = match (b.brain, b.shown) {
                (Some(br), true) => {
                    let scale = { let d = unsafe { GetDpiForWindow(b.hwnd) }; if d == 0 { 1.0 } else { d as f32 / 96.0 } };
                    let (w, h) = (b.rect.right - b.rect.left, b.rect.bottom - b.rect.top);
                    let clip = RECT {
                        left: ((br.x - 1.0) * scale).floor() as i32,
                        top: 0,
                        right: ((br.x + br.size * 1.5 + 1.0) * scale).ceil() as i32,
                        bottom: h,
                    };
                    let (bgc, radius, wd, hd) = b.bg;
                    let pos = POINT { x: b.rect.left, y: b.rect.top };
                    let (dark, t) = (self.dark, self.anim_t);
                    let ox = clip.left as f32 / scale;
                    let at = ui::Brain { x: br.x - ox, ..br };
                    if b.brain_surf.is_none() {
                        b.brain_surf = Surface::new(&self.gfx).ok();
                    }
                    match &mut b.brain_surf {
                        Some(bs) => bs.present_part(&self.gfx, &b.surf, b.hwnd, pos, w, h, scale, clip, |p| {
                            p.fill(gfx::rect(-ox, 4.0, wd - ox, hd - 4.0), radius, bgc);
                            ui::brain_frame(p, &at, &style, dark, f, t);
                        }),
                        None => false,
                    }
                }
                _ => false,
            };
            if !done {
                self.draw_side(side, true);
            }
        }
    }

    fn check_config(&mut self) {
        let m = config::mtime();
        if m == self.cfg_mtime {
            return;
        }
        self.cfg_mtime = m;
        self.reload();
    }

    fn reload(&mut self) {
        match config::load() {
            Ok(c) => {
                self.cfg = c;
                self.cfg_error = None;
                let refresh = self.cfg.bar.refresh_ms.max(250);
                self.hist.set_cap(self.cfg.popup.history_seconds.max(10) as usize * 1000 / refresh as usize);
                unsafe {
                    SetCoalescableTimer(Some(self.bar), T_TICK, refresh, None, refresh / 10);
                }
                if let Ok(mut g) = self.usage.cfg.lock() {
                    *g = (self.cfg.claude.clone(), self.cfg.codex.clone());
                }
                self.usage_thread.unpark();
                self.gfx.clear_cache();
                if let Some(s) = &mut self.settings {
                    s.st.load(&self.cfg);
                }
                self.draw_settings();
            }
            Err(e) => self.cfg_error = Some(e),
        }
        self.invalidate();
    }

    /// Something changed in the settings window: apply it now, and save it if asked.
    fn settings_changed(&mut self, save: bool) {
        if let Some(s) = &self.settings {
            self.cfg.items = s.st.items();
        }
        if save && config::save(&self.cfg).is_ok() {
            self.cfg_mtime = config::mtime();
        }
        let refresh = self.cfg.bar.refresh_ms.max(250);
        unsafe {
            SetCoalescableTimer(Some(self.bar), T_TICK, refresh, None, refresh / 10);
        }
        if let Ok(mut g) = self.usage.cfg.lock() {
            *g = (self.cfg.claude.clone(), self.cfg.codex.clone());
        }
        if save {
            self.usage_thread.unpark();
        }
        self.cfg_error = None;
        self.invalidate();
        self.draw_bar(true);
        self.draw_settings();
    }

    fn open_settings(&mut self) {
        if let Some(s) = &self.settings {
            unsafe {
                let _ = ShowWindow(s.hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(s.hwnd);
            }
            return;
        }
        self.hide_popup();
        unsafe {
            let Ok(hinst) = GetModuleHandleW(None) else { return };
            let Ok(hwnd) = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_APPWINDOW,
                w!("InfoBarSettings"),
                w!("InfoBar settings"),
                WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(hinst.into()),
                None,
            ) else {
                return;
            };
            let Ok(surf) = Surface::new(&self.gfx) else {
                let _ = DestroyWindow(hwnd);
                return;
            };
            // centre on the screen with the taskbar
            let dpi = GetDpiForWindow(hwnd);
            let k = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
            let (w, h) = ((settings::W * k) as i32, (settings::H * k) as i32);
            let mon = self.monitor;
            let x = mon.left + ((mon.right - mon.left) - w) / 2;
            let y = mon.top + ((mon.bottom - mon.top) - h) / 2;
            let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            self.settings = Some(SetWin { hwnd, surf, st: settings::State::new(&self.cfg, startup_enabled()), hits: Vec::new(), tracking: false });
            self.draw_settings();
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
    }

    fn close_settings(&mut self) {
        if let Some(s) = self.settings.take() {
            unsafe {
                let _ = DestroyWindow(s.hwnd);
            }
        }
    }

    fn draw_settings(&mut self) {
        let dark = self.dark;
        let Some(s) = &mut self.settings else { return };
        let dpi = unsafe { GetDpiForWindow(s.hwnd) };
        let k = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(s.hwnd, &mut r);
        }
        let (w, h) = ((settings::W * k).ceil() as i32, (settings::H * k).ceil() as i32);
        let cfg = &self.cfg;
        let st = &s.st;
        let mut hits = Vec::new();
        s.surf.present(&self.gfx, s.hwnd, POINT { x: r.left, y: r.top }, w, h, k, 255, |p| hits = settings::draw(p, cfg, st, dark));
        s.hits = hits;
    }

    /// Settings window: point in pixels -> DIPs.
    fn settings_pt(&self, lp: LPARAM) -> (f32, f32) {
        let hwnd = self.settings.as_ref().map(|s| s.hwnd).unwrap_or_default();
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let k = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        ((lp.0 & 0xFFFF) as i16 as f32 / k, ((lp.0 >> 16) & 0xFFFF) as i16 as f32 / k)
    }

    fn settings_hit(&self, x: f32, y: f32) -> Option<(String, [f32; 4])> {
        let s = self.settings.as_ref()?;
        s.hits.iter().find(|(_, r)| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]).cloned()
    }

    /// Move a slider to the mouse. Returns true if the value changed.
    fn settings_drag(&mut self, x: f32) -> bool {
        let Some(s) = &self.settings else { return false };
        let Some(id) = s.st.drag.clone() else { return false };
        let Some((_, r)) = s.hits.iter().find(|h| h.0 == id).cloned() else { return false };
        let (x0, x1) = (r[0] + 10.0, r[2] - 10.0);
        let key = id.trim_start_matches("sld:");
        settings::slide(&mut self.cfg, key, (x - x0) / (x1 - x0).max(1.0))
    }

    /// Find the taskbar and decide where the bar goes and whether it should be visible.
    fn locate(&mut self) {
        unsafe {
            let Ok(tb) = FindWindowW(w!("Shell_TrayWnd"), None) else {
                self.set_hidden(true);
                return;
            };
            let mut r = RECT::default();
            let _ = GetWindowRect(tb, &mut r);
            let mon = MonitorFromWindow(tb, MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(mon, &mut mi);
            self.taskbar = r;
            self.monitor = mi.rcMonitor;

            let auto_hidden = r.top >= mi.rcMonitor.bottom - 4 || r.bottom <= mi.rcMonitor.top + 4;
            let fullscreen = self.cfg.bar.hide_on_fullscreen && fullscreen_app(mi.rcMonitor, tb);
            if auto_hidden || fullscreen {
                // Only hide when it lasts: gestures and Show desktop flash a full-screen
                // window for a moment, and the bar should not blink away for that.
                let since = *self.hide_since.get_or_insert_with(std::time::Instant::now);
                if since.elapsed().as_millis() >= 600 {
                    self.set_hidden(true);
                }
            } else {
                self.hide_since = None;
                self.set_hidden(false);
            }
            if self.hidden {
                return;
            }
            // keep us above the taskbar (it raises itself when clicked)
            for b in &self.bars {
                if b.shown {
                    let _ = SetWindowPos(b.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSENDCHANGING);
                }
            }
        }
    }

    fn invalidate(&mut self) {
        for b in &mut self.bars {
            b.key.clear();
        }
    }

    /// Index of the bar a window handle belongs to.
    fn side_of(&self, hwnd: HWND) -> usize {
        if self.bars[1].hwnd == hwnd { 1 } else { 0 }
    }

    fn set_hidden(&mut self, hide: bool) {
        if hide == self.hidden {
            return;
        }
        self.hidden = hide;
        for b in &mut self.bars {
            if hide && b.shown {
                unsafe {
                    let _ = ShowWindow(b.hwnd, SW_HIDE);
                }
                b.shown = false;
            }
        }
        if hide {
            self.hide_popup();
        }
        self.invalidate();
    }

    fn scale(&self) -> f32 {
        let dpi = unsafe { GetDpiForWindow(self.bar) };
        if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
    }

    fn draw_bar(&mut self, force: bool) {
        for side in 0..2 {
            self.draw_side(side, force);
        }
    }

    fn draw_side(&mut self, side: usize, force: bool) {
        if self.hidden {
            return;
        }
        let (snap, usage) = self.ctx();
        let ctx = Ctx {
            cfg: &self.cfg,
            snap: &snap,
            hist: &self.hist,
            usage: &usage,
            dark: self.dark,
            error: self.cfg_error.as_deref(),
            now: now_unix(),
            hits: Default::default(),
            brain: Default::default(),
            hover: None,
            apps: &[],
            boost: None,
            confirm: None,
            sensors_open: false,
            chart: 0,
            anim: self.anim_on().then_some(self.anim_t),
        };
        let has_items = ui::has_items(&ctx, side);
        let b = &mut self.bars[side];
        if !has_items {
            if b.shown {
                unsafe {
                    let _ = ShowWindow(b.hwnd, SW_HIDE);
                }
                b.shown = false;
            }
            return;
        }
        let key = ui::bar_key(&ctx, side);
        let tb = self.taskbar;
        let geo_key = format!("{key}#{},{},{},{}", tb.left, tb.top, tb.right, tb.bottom);
        if !force && b.shown && geo_key == b.key {
            return; // nothing visible changed: skip the redraw entirely
        }
        b.key = geo_key;

        let dpi = unsafe { GetDpiForWindow(b.hwnd) };
        let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        let h_px = tb.bottom - tb.top;
        let h_dip = h_px as f32 / scale;
        let gfx = &self.gfx;
        let width_dip = {
            let mut p = b.surf.measurer(gfx);
            ui::bar(&mut p, &ctx, h_dip, false, side)
        };
        let w_px = (width_dip * scale).ceil() as i32;
        let tray = || unsafe {
            FindWindowW(w!("Shell_TrayWnd"), None)
                .ok()
                .and_then(|tbw| FindWindowExW(Some(tbw), None, w!("TrayNotifyWnd"), None).ok())
                .map(|t| {
                    let mut r = RECT::default();
                    let _ = GetWindowRect(t, &mut r);
                    r.left
                })
                .unwrap_or(tb.right)
        };
        let x = if side == 1 {
            tray() - w_px - (self.cfg.bar.right_offset * scale) as i32
        } else if self.cfg.bar.anchor == "right" {
            tray() - w_px - (self.cfg.bar.offset * scale) as i32
        } else {
            tb.left + (self.cfg.bar.offset * scale) as i32
        };
        let pos = POINT { x, y: tb.top };
        b.rect = RECT { left: x, top: tb.top, right: x + w_px, bottom: tb.bottom };
        let bg = util::parse_color(&self.cfg.bar.background).unwrap_or(util::rgba(0, 0, 0, 1.0 / 255.0));
        let radius = self.cfg.bar.corner_radius;
        b.surf.present(gfx, b.hwnd, pos, w_px, h_px, scale, 255, |p| {
            // a nearly invisible background keeps the whole strip clickable / hoverable
            let bg = if bg.a < 1.0 / 255.0 { util::rgba(0, 0, 0, 1.0 / 255.0) } else { bg };
            p.fill(gfx::rect(0.0, 4.0, width_dip, h_dip - 4.0), radius, bg);
            ui::bar(p, &ctx, h_dip, true, side);
        });
        b.hits = ctx.hits.take();
        b.brain = ctx.brain.get();
        b.bg = (if bg.a < 1.0 / 255.0 { util::rgba(0, 0, 0, 1.0 / 255.0) } else { bg }, radius, width_dip, h_dip);
        if !b.shown {
            b.shown = true;
            unsafe {
                let _ = SetWindowPos(b.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
    }

    fn draw_popup(&mut self) {
        let (snap, usage) = self.ctx();
        let ctx = Ctx {
            cfg: &self.cfg,
            snap: &snap,
            hist: &self.hist,
            usage: &usage,
            dark: self.dark,
            error: self.cfg_error.as_deref(),
            now: now_unix(),
            hits: Default::default(),
            brain: Default::default(),
            hover: self.pop_hover.clone(),
            apps: &self.apps,
            boost: if self.boosting { Some(ui::FREEING.into()) } else { self.boost.clone() },
            confirm: self.confirm.as_ref().map(|c| c.0.as_str()),
            sensors_open: self.sensors_open,
            chart: self.chart,
            anim: None,
        };
        let scale = self.scale();
        let (w_dip, h_dip) = ui::popup_size(&ctx);
        let (w, h) = ((w_dip * scale).ceil() as i32, (h_dip * scale).ceil() as i32);
        let gap = (8.0 * scale) as i32;
        let br = self.bars[self.popup_from].rect;
        // left bar: popup starts at the bar's left edge; right bar: ends at its right edge
        let mut x = if self.popup_from == 1 { br.right - w } else { br.left };
        x = x.min(self.monitor.right - w - gap).max(self.monitor.left + gap);
        let y = if self.taskbar.top > self.monitor.top + 4 { self.taskbar.top - h - gap } else { self.taskbar.bottom + gap };
        let alpha = self.fade;
        let gfx = &self.gfx;
        self.pop_surf.present(gfx, self.popup, POINT { x, y }, w, h, scale, alpha, |p| ui::popup(p, &ctx, w_dip, h_dip));
        self.popup_hits = ctx.hits.take();
    }

    /// Which clickable area (if any) is at a client point given in pixels.
    fn hit(&self, hits: &[(String, [f32; 4])], lp: LPARAM) -> Option<String> {
        let s = self.scale();
        let x = (lp.0 & 0xFFFF) as i16 as f32 / s;
        let y = ((lp.0 >> 16) & 0xFFFF) as i16 as f32 / s;
        hits.iter().find(|(_, r)| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]).map(|h| h.0.clone())
    }

    /// When the power source changes, apply the mode remembered for it.
    /// A manual switch in between is left alone until the next plug / unplug.
    fn auto_power(&mut self) {
        let Some((_, ac)) = self.snap.battery else { return };
        match self.last_ac {
            // Plugged in or unplugged: bring back the mode remembered for the new source.
            Some(prev) if prev != ac => {
                self.last_ac = Some(ac);
                self.apply_power_rule(ac);
            }
            // Start-up: never change the mode, just note the source.
            None => self.last_ac = Some(ac),
            _ => {}
        }
        // Remember whatever mode is in use on this source, even if it was changed in
        // Windows Settings. So "plugged in" and "on battery" can never disagree with reality.
        if let Some(i) = self.snap.power {
            let saved = if ac { &self.cfg.power.on_ac } else { &self.cfg.power.on_battery };
            if power::index_of(saved) != Some(i) && config::save_power_rule(ac, power::KEYS[i]).is_ok() {
                self.cfg_mtime = config::mtime();
                if ac {
                    self.cfg.power.on_ac = power::KEYS[i].into();
                } else {
                    self.cfg.power.on_battery = power::KEYS[i].into();
                }
            }
        }
    }

    fn apply_power_rule(&mut self, ac: bool) {
        let rule = if ac { &self.cfg.power.on_ac } else { &self.cfg.power.on_battery };
        if let Some(i) = power::index_of(rule) {
            if self.snap.power != Some(i) && power::set_mode(i) {
                self.snap.power = Some(i);
                self.invalidate();
            }
        }
    }

    /// The user picked a mode: apply it now and remember it for the current power source,
    /// so plugging in / unplugging later brings back each source's own choice.
    /// Fold or unfold a pop-up card, and remember it.
    fn toggle_fold(&mut self, name: &str) {
        let f = &mut self.cfg.popup.folded;
        match f.iter().position(|x| x == name) {
            Some(i) => {
                f.remove(i);
            }
            None => f.push(name.to_string()),
        }
        if config::save_popup_folded(&self.cfg.popup.folded).is_ok() {
            self.cfg_mtime = config::mtime();
        }
        self.draw_popup();
    }

    fn choose_mode(&mut self, i: usize) {
        power::set_mode(i);
        if let Some((_, ac)) = self.snap.battery {
            if config::save_power_rule(ac, power::KEYS[i]).is_ok() {
                self.cfg_mtime = config::mtime();
                if ac {
                    self.cfg.power.on_ac = power::KEYS[i].into();
                } else {
                    self.cfg.power.on_battery = power::KEYS[i].into();
                }
            }
        }
        self.after_power_change();
    }

    fn after_power_change(&mut self) {
        self.snap.power = power::current_mode();
        self.invalidate();
        self.draw_bar(true);
        if self.popup_on {
            self.draw_popup();
        }
    }

    fn show_popup(&mut self, pin: bool, from: usize) {
        self.pinned = pin;
        if self.popup_on {
            return;
        }
        self.popup_from = from;
        self.popup_on = true;
        self.fade = if self.cfg.popup.fade_ms == 0 { 255 } else { 0 };
        self.sensors.want_battery = true;
        self.snap = self.sensors.sample(false);
        self.snap.power = power::current_mode();
        self.usage_thread.unpark(); // fresh usage numbers
        self.refresh_apps(true);
        self.boost = None;
        self.confirm = None;
        self.draw_popup();
        unsafe {
            let _ = SetWindowPos(self.popup, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            SetTimer(Some(self.bar), T_POPUP, 120, None);
            if self.fade < 255 {
                SetTimer(Some(self.bar), T_FADE, 15, None);
            }
        }
    }

    fn hide_popup(&mut self) {
        if !self.popup_on {
            return;
        }
        self.popup_on = false;
        self.pinned = false;
        unsafe {
            let _ = ShowWindow(self.popup, SW_HIDE);
            let _ = KillTimer(Some(self.bar), T_POPUP);
            let _ = KillTimer(Some(self.bar), T_FADE);
        }
        // Stay light while hidden: free the pop-up's pixels and the app list.
        self.pop_surf.release();
        self.apps = Vec::new();
    }

    /// Every 120 ms while the popup is open: close it when the mouse has left
    /// (hover mode) or when the user clicks somewhere else (pinned mode).
    fn popup_watch(&mut self) {
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        let mut pr = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.popup, &mut pr);
        }
        let inside = |r: &RECT, m: i32| pt.x >= r.left - m && pt.x < r.right + m && pt.y >= r.top - m && pt.y < r.bottom + m;
        let br = self.bars[self.popup_from].rect;
        // the gap between bar and popup (popup is above a bottom taskbar, below a top one)
        let gap = RECT {
            left: pr.left.min(br.left),
            top: pr.bottom.min(br.bottom),
            right: pr.right.max(br.right),
            bottom: pr.top.max(br.top),
        };
        let over = inside(&br, 0) || inside(&pr, 0) || inside(&gap, 0);
        // the mouse left the pop-up: drop the hover highlight
        if !inside(&pr, 0) && self.pop_hover.is_some() {
            self.pop_hover = None;
            self.draw_popup();
        }
        if self.pinned {
            let down = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000 != 0 || GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000 != 0 };
            if down && !over {
                self.hide_popup();
            }
        } else if !over {
            self.hide_popup();
        }
    }
}

/// Is a real app (a game, a video) covering the whole screen?
/// Windows' own shell windows never count: the desktop, the taskbar, Task View,
/// Alt-Tab and the animation window used by touchpad gestures and Show desktop.
fn fullscreen_app(mon: RECT, taskbar: HWND) -> bool {
    unsafe {
        if let Ok(st) = SHQueryUserNotificationState() {
            if st == QUNS_RUNNING_D3D_FULL_SCREEN || st == QUNS_PRESENTATION_MODE {
                return true;
            }
        }
        let fg = GetForegroundWindow();
        if fg.is_invalid() {
            return false;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, &mut cls) as usize;
        let cls = String::from_utf16_lossy(&cls[..n]);
        if matches!(
            cls.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "InfoBarBar"
                | "InfoBarPopup"
                | "InfoBarSettings"
                | "ForegroundStaging"
                | "XamlExplorerHostIslandWindow"
                | "MultitaskingViewFrame"
                | "TaskSwitcherWnd"
                | "Windows.UI.Core.CoreWindow"
                | "TopLevelWindowForOverflowXamlIsland"
        ) {
            return false;
        }
        if !IsWindowVisible(fg).as_bool() {
            return false;
        }
        // anything else owned by Explorer (the shell) is not an app going full screen
        let (mut fp, mut tp) = (0u32, 0u32);
        GetWindowThreadProcessId(fg, Some(&mut fp));
        GetWindowThreadProcessId(taskbar, Some(&mut tp));
        if fp != 0 && fp == tp {
            return false;
        }
        let mut r = RECT::default();
        let _ = GetWindowRect(fg, &mut r);
        r.left <= mon.left && r.top <= mon.top && r.right >= mon.right && r.bottom >= mon.bottom
    }
}

fn system_dark() -> bool {
    let mut v: u32 = 1;
    let mut sz = size_of::<u32>() as u32;
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut _),
            Some(&mut sz),
        );
    }
    v == 0
}

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

fn startup_enabled() -> bool {
    let mut sz = 0u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, w!("InfoBar"), RRF_RT_REG_SZ, None, None, Some(&mut sz)).is_ok() }
}

fn set_startup(on: bool) {
    unsafe {
        if on {
            let exe = std::env::current_exe().unwrap_or_default();
            let val = wide(&format!("\"{}\"", exe.display()));
            let bytes = std::slice::from_raw_parts(val.as_ptr() as *const u8, val.len() * 2);
            let mut key = HKEY::default();
            if RegCreateKeyW(HKEY_CURRENT_USER, RUN_KEY, &mut key).is_ok() {
                let _ = RegSetValueExW(key, w!("InfoBar"), None, REG_SZ, Some(bytes));
                let _ = RegCloseKey(key);
            }
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("InfoBar"));
        }
    }
}

fn open(path: &std::path::Path) {
    let p = wide(&path.display().to_string());
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(p.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

fn show_menu(bar: HWND) {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let add = |id: usize, text: &str, flags: MENU_ITEM_FLAGS| {
            let t = wide(text);
            let _ = AppendMenuW(m, flags, id, PCWSTR(t.as_ptr()));
        };
        // Power mode + power plan submenus
        let cur = power::current_mode();
        if let Ok(sub) = CreatePopupMenu() {
            for (i, m) in power::MODES.iter().enumerate() {
                let t = wide(m.1);
                let f = if cur == Some(i) { MF_STRING | MF_CHECKED } else { MF_STRING };
                let _ = AppendMenuW(sub, f, MENU_MODE + i, PCWSTR(t.as_ptr()));
            }
            let t = wide("Power mode");
            let _ = AppendMenuW(m, MF_POPUP, sub.0 as usize, PCWSTR(t.as_ptr()));
        }
        let plans = power::plans();
        if plans.len() > 1 {
            if let Ok(sub) = CreatePopupMenu() {
                for (i, (_, name, on)) in plans.iter().enumerate() {
                    let t = wide(name);
                    let f = if *on { MF_STRING | MF_CHECKED } else { MF_STRING };
                    let _ = AppendMenuW(sub, f, MENU_PLAN + i, PCWSTR(t.as_ptr()));
                }
                let t = wide("Power plan");
                let _ = AppendMenuW(m, MF_POPUP, sub.0 as usize, PCWSTR(t.as_ptr()));
            }
        }
        add(0, "", MF_SEPARATOR);
        add(MENU_SETTINGS, "Settings…", MF_STRING);
        add(MENU_FOLDER, "Open settings file", MF_STRING);
        add(MENU_RELOAD, "Reload", MF_STRING);
        add(0, "", MF_SEPARATOR);
        add(MENU_UPDATE, "Check for updates…", MF_STRING);
        add(MENU_STARTUP, "Start with Windows", if startup_enabled() { MF_STRING | MF_CHECKED } else { MF_STRING });
        add(0, "", MF_SEPARATOR);
        add(MENU_EXIT, "Exit InfoBar", MF_STRING);
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(bar);
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, None, bar, None);
        let _ = DestroyMenu(m);
        match cmd.0 as usize {
            MENU_SETTINGS => {
                with_app(|a| a.open_settings());
            }
            MENU_FOLDER => open(&config::path()),
            MENU_RELOAD => {
                with_app(|a| {
                    a.reload();
                    a.dark = system_dark();
                    a.tick(false);
                });
            }
            MENU_UPDATE => {
                with_app(|a| {
                    a.open_settings();
                    if let Some(s) = &mut a.settings {
                        s.st.tab = 2;
                        s.st.update = update::check();
                    }
                    a.draw_settings();
                });
            }
            MENU_STARTUP => set_startup(!startup_enabled()),
            MENU_EXIT => PostQuitMessage(0),
            c if (MENU_MODE..MENU_MODE + power::MODES.len()).contains(&c) => {
                with_app(|a| a.choose_mode(c - MENU_MODE));
            }
            c if c >= MENU_PLAN && c < MENU_PLAN + plans.len() => {
                power::set_plan(&plans[c - MENU_PLAN].0);
                with_app(|a| a.after_power_change());
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn bar_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            match wp.0 {
                T_TICK => {
                    with_app(|a| a.tick(true));
                }
                T_POPUP => {
                    with_app(|a| a.popup_watch());
                }
                T_ANIM => {
                    with_app(|a| a.anim_frame());
                }
                T_FADE => {
                    with_app(|a| {
                        let step = (255.0 * 15.0 / a.cfg.popup.fade_ms.max(1) as f32) as u16;
                        a.fade = (a.fade as u16 + step.max(1)).min(255) as u8;
                        a.pop_surf.set_alpha(a.popup, a.fade);
                        if a.fade == 255 {
                            unsafe {
                                let _ = KillTimer(Some(hwnd), T_FADE);
                            }
                        }
                    });
                }
                T_SHOW => {
                    unsafe {
                        let _ = KillTimer(Some(hwnd), T_SHOW);
                    }
                    with_app(|a| {
                        let mut pt = POINT::default();
                        unsafe {
                            let _ = GetCursorPos(&mut pt);
                        }
                        let side = a.side_of(hwnd);
                        let r = a.bars[side].rect;
                        if pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom {
                            a.show_popup(false, side);
                        }
                    });
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            with_app(|a| {
                if !a.tracking {
                    a.tracking = true;
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    unsafe {
                        let _ = TrackMouseEvent(&mut t);
                    }
                    if a.cfg.popup.trigger == "hover" && !a.popup_on {
                        unsafe {
                            SetTimer(Some(hwnd), T_SHOW, a.cfg.popup.hover_delay_ms.max(1), None);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_app(|a| a.tracking = false);
            unsafe {
                let _ = KillTimer(Some(hwnd), T_SHOW);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            with_app(|a| {
                unsafe {
                    let _ = KillTimer(Some(hwnd), T_SHOW);
                }
                let side = a.side_of(hwnd);
                if a.hit(&a.bars[side].hits, lp).as_deref() == Some("power") {
                    let next = (power::current_mode().unwrap_or(1) + 1) % power::MODES.len();
                    a.choose_mode(next);
                } else if a.popup_on && a.pinned {
                    a.hide_popup();
                } else if a.popup_on {
                    a.pinned = true;
                } else {
                    a.show_popup(true, side);
                }
            });
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_MENU, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_APP_MENU => {
            with_app(|a| a.hide_popup());
            show_menu(hwnd);
            LRESULT(0)
        }
        WM_APP_SETTINGS => {
            with_app(|a| a.open_settings());
            LRESULT(0)
        }
        WM_APP_FREED => {
            with_app(|a| {
                a.boosting = false;
                let gb = wp.0 as f64 / 1_073_741_824.0;
                a.boost = Some(if wp.0 < 50 << 20 {
                    "Memory was already in good shape".into()
                } else if gb >= 1.0 {
                    format!("Freed {gb:.1} GB")
                } else {
                    format!("Freed {:.0} MB", wp.0 as f64 / 1_048_576.0)
                });
                if a.popup_on {
                    a.snap = a.sensors.sample(false);
                    a.refresh_apps(true);
                    a.draw_popup();
                }
            });
            LRESULT(0)
        }
        WM_APP_USAGE => {
            with_app(|a| {
                a.draw_bar(false);
                if a.popup_on {
                    a.draw_popup();
                }
            });
            LRESULT(0)
        }
        WM_APP_FOREGROUND => {
            with_app(|a| a.tick(false));
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
            with_app(|a| {
                a.dark = system_dark();
                a.invalidate();
                a.tick(false);
            });
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONUP => {
            with_app(|a| {
                a.pinned = true;
                if let Some(h) = a.hit(&a.popup_hits, lp) {
                    if let Some(i) = h.strip_prefix("power:").and_then(|i| i.parse().ok()) {
                        a.choose_mode(i);
                    } else if h == "boost" || h.starts_with("close:") {
                        a.memory_click(&h);
                    } else if h == "sensors" {
                        a.sensors_open = !a.sensors_open;
                        a.draw_popup();
                    } else if let Some(n) = h.strip_prefix("fold:") {
                        a.toggle_fold(n);
                    } else if let Some(v) = h.strip_prefix("chart:").and_then(|v| v.parse().ok()) {
                        a.chart = v;
                        a.draw_popup();
                    } else if h == "settings" {
                        unsafe {
                            let _ = PostMessageW(Some(a.bar), WM_APP_SETTINGS, WPARAM(0), LPARAM(0));
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            with_app(|a| {
                unsafe {
                    let _ = PostMessageW(Some(a.bar), WM_APP_MENU, WPARAM(0), LPARAM(0));
                }
            });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            with_app(|a| {
                let h = a.hit(&a.popup_hits, lp);
                if h != a.pop_hover {
                    a.pop_hover = h;
                    a.draw_popup();
                }
            });
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // a hand over anything that can be clicked (chart bars only show details)
        WM_SETCURSOR => {
            let clickable = with_app(|a| a.pop_hover.as_deref().is_some_and(|h| !h.starts_with("h:") && !h.starts_with("d:"))).unwrap_or(false);
            if clickable {
                unsafe {
                    if let Ok(c) = LoadCursorW(None, IDC_HAND) {
                        SetCursor(Some(c));
                    }
                }
                LRESULT(1)
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
            }
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

unsafe extern "system" fn settings_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => {
            // drag the window by its title bar (but not by the close button)
            let mut pt = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut pt);
            }
            let dpi = unsafe { GetDpiForWindow(hwnd) };
            let k = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
            let (x, y) = (pt.x as f32 / k, pt.y as f32 / k);
            if y >= 0.0 && y < settings::TITLE_H && x < settings::W - 48.0 { LRESULT(HTCAPTION as isize) } else { LRESULT(HTCLIENT as isize) }
        }
        WM_MOUSEMOVE => {
            with_app(|a| {
                let (x, y) = a.settings_pt(lp);
                // moving a row: it follows the mouse; the list scrolls near its edges
                if let Some(s) = &mut a.settings {
                    if let Some(d) = &mut s.st.reorder {
                        d.y = y;
                        let (v0, v1) = settings::list_view();
                        if y < v0 + 24.0 {
                            settings::scroll_by(&mut s.st, -10.0);
                        } else if y > v1 - 24.0 {
                            settings::scroll_by(&mut s.st, 10.0);
                        }
                        a.draw_settings();
                        return;
                    }
                }
                let dragging = a.settings.as_ref().is_some_and(|s| s.st.drag.is_some());
                if dragging {
                    if a.settings_drag(x) {
                        a.settings_changed(false);
                    }
                    return;
                }
                let h = a.settings_hit(x, y).map(|h| h.0);
                if let Some(s) = &mut a.settings {
                    if !s.tracking {
                        s.tracking = true;
                        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        unsafe {
                            let _ = TrackMouseEvent(&mut t);
                        }
                    }
                    if s.st.hover != h {
                        s.st.hover = h;
                        a.draw_settings();
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            with_app(|a| {
                let delta = ((wp.0 >> 16) & 0xFFFF) as u16 as i16 as f32;
                let moved = a.settings.as_mut().is_some_and(|s| s.st.tab == 0 && settings::scroll_by(&mut s.st, -delta / 120.0 * 48.0));
                if moved {
                    a.draw_settings();
                }
            });
            LRESULT(0)
        }
        // a move cursor over a row's handle, and while a row is being moved
        WM_SETCURSOR if (lp.0 & 0xFFFF) as u32 == HTCLIENT => {
            let grab = with_app(|a| a.settings.as_ref().is_some_and(|s| s.st.reorder.is_some() || s.st.hover.as_deref().is_some_and(|h| h.ends_with(":grip")))).unwrap_or(false);
            if grab {
                unsafe {
                    if let Ok(c) = LoadCursorW(None, IDC_SIZEALL) {
                        SetCursor(Some(c));
                    }
                }
                LRESULT(1)
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
            }
        }
        WM_MOUSELEAVE => {
            with_app(|a| {
                if let Some(s) = &mut a.settings {
                    s.tracking = false;
                    if s.st.hover.take().is_some() {
                        a.draw_settings();
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            with_app(|a| {
                let (x, y) = a.settings_pt(lp);
                if let Some((id, hr)) = a.settings_hit(x, y) {
                    if let Some(i) = id.strip_prefix("row:").and_then(|r| r.strip_suffix(":grip")).and_then(|i| i.parse::<usize>().ok()) {
                        // pick the row up
                        if let Some(s) = &mut a.settings {
                            s.st.reorder = Some(settings::Reorder { from: i, y, grab: y - hr[1] });
                        }
                        unsafe {
                            SetCapture(hwnd);
                        }
                        a.draw_settings();
                    } else if id.starts_with("sld:") {
                        if let Some(s) = &mut a.settings {
                            s.st.drag = Some(id);
                        }
                        unsafe {
                            SetCapture(hwnd);
                        }
                        if a.settings_drag(x) {
                            a.settings_changed(false);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let act = with_app(|a| {
                let (x, y) = a.settings_pt(lp);
                // drop a moved row
                if let Some(changed) = a.settings.as_mut().filter(|s| s.st.reorder.is_some()).map(|s| settings::drop_row(&mut s.st)) {
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    if changed {
                        a.settings_changed(true);
                    } else {
                        a.draw_settings();
                    }
                    return None;
                }
                let was_drag = a.settings.as_mut().and_then(|s| s.st.drag.take()).is_some();
                if was_drag {
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    a.settings_changed(true);
                    return None;
                }
                let id = a.settings_hit(x, y)?.0;
                let s = a.settings.as_mut()?;
                let act = settings::click(&id, &mut a.cfg, &mut s.st);
                match act {
                    settings::Act::None => {}
                    settings::Act::Redraw => a.draw_settings(),
                    settings::Act::Save => a.settings_changed(true),
                    settings::Act::Startup => {
                        let on = a.settings.as_ref().is_some_and(|s| s.st.startup);
                        set_startup(on);
                        if let Some(s) = &mut a.settings {
                            s.st.startup = startup_enabled();
                        }
                        a.draw_settings();
                    }
                    settings::Act::Reset => {
                        let power = a.cfg.power.clone();
                        a.cfg = Config::default();
                        a.cfg.power = power;
                        if let Some(s) = &mut a.settings {
                            s.st.load(&a.cfg);
                        }
                        a.settings_changed(true);
                    }
                    settings::Act::OpenFile | settings::Act::Close => return Some(act),
                }
                None
            })
            .flatten();
            // run these outside the app borrow (they can re-enter the message loop)
            match act {
                Some(settings::Act::OpenFile) => open(&config::path()),
                Some(settings::Act::Close) => {
                    with_app(|a| a.close_settings());
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => {
            with_app(|a| a.close_settings());
            LRESULT(0)
        }
        WM_CLOSE => {
            with_app(|a| a.close_settings());
            LRESULT(0)
        }
        WM_DPICHANGED => {
            with_app(|a| a.draw_settings());
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// `infobar.exe --probe`: print what the sensors and log readers see, then exit.
fn probe() {
    unsafe {
        let _ = windows::Win32::System::Console::AttachConsole(windows::Win32::System::Console::ATTACH_PARENT_PROCESS);
    }
    let cfg = config::load().unwrap_or_default();
    if std::env::args().any(|a| a == "--timing") {
        sensors::timing();
        return;
    }
    let mut s = Sensors::new();
    s.sample(true);
    std::thread::sleep(std::time::Duration::from_millis(1000));
    let t = std::time::Instant::now();
    let snap = s.sample(true);
    println!("sensor sample took {:?}", t.elapsed());
    println!("{snap:#?}");
    let t = std::time::Instant::now();
    let d = usage::probe(&cfg.claude, &cfg.codex);
    println!("usage scan took {:?}", t.elapsed());
    println!("{d:#?}");
}
