//! User settings, stored as JSON in %APPDATA%\InfoBar\config.json.
//! The file is created with defaults on first run and reloaded automatically when saved.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    /// The strip drawn on the taskbar.
    pub bar: Bar,
    /// The overview panel shown on hover / click.
    pub popup: Popup,
    /// What the bar shows, left to right.
    pub items: Vec<Item>,
    pub colors: Colors,
    pub claude: Claude,
    pub codex: Codex,
    /// Switch power mode automatically when you plug in or unplug.
    pub power: Power,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Bar {
    /// "left" = start of the taskbar, "right" = just left of the system tray.
    pub anchor: String,
    /// Distance in px from the anchor edge.
    pub offset: f32,
    /// Space between items.
    pub item_spacing: f32,
    /// Space between an icon/label and its value.
    pub label_spacing: f32,
    pub font: String,
    pub font_size: f32,
    /// 400 = normal, 600 = semibold.
    pub font_weight: u32,
    pub icon_font: String,
    pub icon_size: f32,
    /// How often sensors are read and the bar redraws (ms).
    pub refresh_ms: u32,
    /// Width of the mini graph / bar styles.
    pub graph_width: f32,
    /// Hide the bar while a fullscreen app (video, game) is in front.
    pub hide_on_fullscreen: bool,
    /// Background behind the items, "#RRGGBBAA". Almost transparent by default.
    pub background: String,
    pub corner_radius: f32,
    pub padding_x: f32,
    /// Gap between the right bar and the system tray.
    pub right_offset: f32,
    /// Text size of stacked (two-line) items, relative to font_size.
    pub stack_scale: f32,
    /// Icons: "3d" (colour, with depth and shine), "flat" (same shapes, one colour)
    /// or "classic" (the Windows icon font).
    pub icon_style: String,
    /// The CPU brain moves: its fill sways and signals run along its grooves, faster
    /// when the CPU is busy (about 6 frames a second when idle, 11 when busy).
    pub animate_cpu: bool,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Popup {
    /// "hover" (open on hover, click pins it) or "click".
    pub trigger: String,
    pub hover_delay_ms: u32,
    pub width: f32,
    pub font_size: f32,
    /// Seconds of history kept for graphs.
    pub history_seconds: u32,
    /// "auto", "dark" or "light".
    pub theme: String,
    pub opacity: f32,
    /// Sections, top to bottom: cpu, memory, gpu, disk, network, battery, claude, codex.
    /// "|" starts a new column.
    pub sections: Vec<String>,
    /// Cards shown folded to one line (claude, codex, power, memory), set with the
    /// chevron in each card's header.
    pub folded: Vec<String>,
    pub fade_ms: u32,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Item {
    /// cpu, cpu_freq, cpu_temp, gpu, gpu_temp, ram, ram_used, disk, net_down, net_up, net,
    /// battery, claude_limits ("5h 20% used (4h 18m) · 7d 38% used (1d 23h)"), claude_5h, claude_7d,
    /// codex_limits, claude_5h_cost, claude_5h_tokens, claude_5h_reset, claude_5h_pct,
    /// claude_today_cost, claude_today_tokens, claude_week_cost, codex_5h, codex_week,
    /// codex_5h_reset, power (click it to switch power mode), clock, text, sep
    pub kind: String,
    /// "text" (default), "graph", "bar" or "ring".
    pub style: String,
    /// Glyph from the icon font, e.g. "\uE950", or a logo: "logo:claude", "logo:openai".
    /// Empty = use `label`.
    pub icon: Option<String>,
    /// Text shown before the value when there is no icon (e.g. "CPU").
    pub label: Option<String>,
    /// Accent colour for icon and graph, "#RRGGBB".
    pub color: Option<String>,
    /// Value turns warn / crit colour above these numbers.
    pub warn: Option<f64>,
    pub crit: Option<f64>,
    /// For kind "text": the text to show. For kind "clock": strftime-like "%H:%M".
    pub text: Option<String>,
    /// "left" (default) or "right" (a second bar next to the system tray).
    pub side: Option<String>,
    /// true = draw this item on a second line under the previous item (two-line stack).
    pub below: bool,
    /// true = join this item to the previous one on the same line, after a slash and
    /// without its own icon ("CPU 56°C / Board 57°C").
    pub join: bool,
    /// Claude / Codex usage: true = show only the 5-hour limit, without the 7-day one.
    pub hide_week: bool,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Colors {
    /// "auto" follows the Windows light/dark taskbar setting.
    pub value: String,
    pub label: String,
    pub warn: String,
    pub crit: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Claude {
    pub enabled: bool,
    /// Override for the Claude config folder (default %USERPROFILE%\.claude).
    pub dir: Option<String>,
    /// Optional: your own 5-hour budget in USD (API-equivalent). Enables claude_5h_pct.
    pub budget_5h_usd: Option<f64>,
    /// Seconds between log scans.
    pub refresh_seconds: u32,
    /// Ask Anthropic for the live plan limits (uses the login Claude Code saved on this PC).
    pub live: bool,
    /// Seconds between live checks (minimum 30).
    pub live_seconds: u32,
    /// USD per million tokens. First entry whose `model` text is found in the model id wins.
    pub prices: Vec<Price>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Price {
    pub model: String,
    pub input: f64,
    pub output: f64,
    pub cache_write_5m: f64,
    pub cache_write_1h: f64,
    pub cache_read: f64,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Codex {
    pub enabled: bool,
    /// Override for the Codex folder (default %USERPROFILE%\.codex).
    pub dir: Option<String>,
    pub refresh_seconds: u32,
    /// Ask OpenAI for the live rate limits (uses the login Codex saved on this PC).
    pub live: bool,
    /// Seconds between live checks (minimum 30).
    pub live_seconds: u32,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Power {
    /// Mode to use when plugged in: "efficiency", "balanced", "performance", or "" = don't change.
    pub on_ac: String,
    /// Mode to use on battery: "efficiency", "balanced", "performance", or "" = don't change.
    pub on_battery: String,
}

// ------------------------------------------------------------------ defaults

impl Default for Bar {
    fn default() -> Self {
        Self {
            anchor: "left".into(),
            offset: 12.0,
            item_spacing: 12.0,
            label_spacing: 5.0,
            font: "Segoe UI Variable Text".into(),
            font_size: 12.5,
            font_weight: 400,
            icon_font: "Segoe Fluent Icons".into(),
            icon_size: 13.0,
            refresh_ms: 1000,
            graph_width: 34.0,
            hide_on_fullscreen: true,
            background: "#00000001".into(),
            corner_radius: 6.0,
            padding_x: 6.0,
            right_offset: 8.0,
            stack_scale: 0.9,
            icon_style: "3d".into(),
            animate_cpu: false,
        }
    }
}

impl Default for Popup {
    fn default() -> Self {
        Self {
            trigger: "hover".into(),
            hover_delay_ms: 350,
            width: 360.0,
            font_size: 12.5,
            history_seconds: 60,
            theme: "auto".into(),
            opacity: 1.0,
            sections: ["claude", "codex", "|", "power", "cpu", "memory", "gpu", "disk", "network", "battery"]
                .map(String::from)
                .to_vec(),
            folded: Vec::new(),
            fade_ms: 120,
        }
    }
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            value: "auto".into(),
            label: "auto".into(),
            warn: "#FFC83D".into(),
            crit: "#FF6B6B".into(),
        }
    }
}

fn price(model: &str, input: f64, output: f64, cache_read: f64) -> Price {
    Price {
        model: model.into(),
        input,
        output,
        cache_write_5m: input * 1.25,
        cache_write_1h: input * 2.0,
        cache_read,
    }
}

impl Default for Claude {
    fn default() -> Self {
        Self {
            enabled: true,
            dir: None,
            budget_5h_usd: None,
            refresh_seconds: 20,
            live: true,
            live_seconds: 60,
            // Anthropic API list prices (USD / 1M tokens) as of 2026-11.
            prices: vec![
                price("fable-5-2", 8.0, 40.0, 0.20),
                price("mythos-5-2", 8.0, 40.0, 0.20),
                price("fable", 10.0, 50.0, 1.0),
                price("mythos", 10.0, 50.0, 1.0),
                price("opus-5-5", 4.0, 20.0, 0.20),
                price("opus", 5.0, 25.0, 0.50),
                price("sonnet-5-5", 2.0, 10.0, 0.10),
                price("sonnet-5", 2.0, 10.0, 0.20),
                price("sonnet", 3.0, 15.0, 0.30),
                price("haiku-5-5", 0.10, 0.50, 0.01),
                price("haiku", 1.0, 5.0, 0.10),
            ],
        }
    }
}

impl Default for Codex {
    fn default() -> Self {
        Self { enabled: true, dir: None, refresh_seconds: 20, live: true, live_seconds: 60 }
    }
}

fn item(kind: &str, icon: &str, color: &str, warn: Option<f64>, crit: Option<f64>) -> Item {
    Item {
        kind: kind.into(),
        style: "text".into(),
        icon: Some(icon.into()),
        color: if color.is_empty() { None } else { Some(color.into()) },
        warn,
        crit,
        ..Default::default()
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bar: Bar::default(),
            popup: Popup::default(),
            items: vec![
                // Claude and Codex plan usage first, on two lines: "5h 51% · 7d 42%"
                item("claude_limits", "logo:claude", "", Some(70.0), Some(90.0)),
                Item { below: true, ..item("codex_limits", "logo:openai", "", Some(70.0), Some(90.0)) },
                Item { kind: "sep".into(), ..Default::default() },
                item("cpu", "\u{E950}", "#FF8FB1", Some(70.0), Some(90.0)),
                item("cpu_freq", "\u{E945}", "#FFC94D", None, None),
                item("ram", "logo:ram", "#FF7A66", Some(80.0), Some(92.0)),
                item("gpu", "\u{E7F4}", "#5CCB7A", Some(80.0), Some(95.0)),
                item("disk", "\u{EC50}", "#F5A742", Some(80.0), Some(95.0)),
                item("net", "\u{E8CB}", "#3CC4E6", None, None),
                Item { kind: "sep".into(), ..Default::default() },
                item("power", "\u{EC4A}", "#FFB547", None, None),
            ],
            colors: Colors::default(),
            claude: Claude::default(),
            codex: Codex::default(),
            power: Power::default(),
        }
    }
}

// ------------------------------------------------------------------ file handling

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| ".".into());
    base.join("InfoBar")
}

pub fn path() -> PathBuf {
    dir().join("config.json")
}

pub fn mtime() -> Option<SystemTime> {
    std::fs::metadata(path()).and_then(|m| m.modified()).ok()
}

/// Load the config. Creates the file with defaults when missing.
/// On a parse error returns Err with a short message (the caller keeps the old config).
pub fn load() -> Result<Config, String> {
    let p = path();
    match std::fs::read_to_string(&p) {
        Ok(s) => {
            let s = s.trim_start_matches('\u{feff}');
            serde_json::from_str(s).map_err(|e| format!("config.json line {}: {}", e.line(), e))
        }
        Err(_) => {
            let c = Config::default();
            let _ = std::fs::create_dir_all(dir());
            let _ = std::fs::write(&p, ascii_json(&serde_json::to_string_pretty(&c).unwrap_or_default()));
            Ok(c)
        }
    }
}

/// Save the whole config (used by the settings window).
pub fn save(c: &Config) -> Result<(), String> {
    let _ = std::fs::create_dir_all(dir());
    let out = serde_json::to_string_pretty(c).map_err(|e| e.to_string())?;
    std::fs::write(path(), ascii_json(&out)).map_err(|e| e.to_string())
}

/// Save one power rule into config.json, keeping everything else in the file.
pub fn save_power_rule(on_ac: bool, value: &str) -> Result<(), String> {
    let p = path();
    let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
    let mut v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let obj = v.as_object_mut().ok_or("config.json is not an object")?;
    let power = obj.entry("power").or_insert_with(|| serde_json::json!({}));
    if !power.is_object() {
        *power = serde_json::json!({});
    }
    power[if on_ac { "on_ac" } else { "on_battery" }] = serde_json::Value::String(value.to_string());
    let out = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    std::fs::write(&p, ascii_json(&out)).map_err(|e| e.to_string())
}

/// Save which pop-up cards are folded, keeping everything else in config.json.
pub fn save_popup_folded(list: &[String]) -> Result<(), String> {
    let p = path();
    let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
    let mut v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let obj = v.as_object_mut().ok_or("config.json is not an object")?;
    let popup = obj.entry("popup").or_insert_with(|| serde_json::json!({}));
    if !popup.is_object() {
        *popup = serde_json::json!({});
    }
    popup["folded"] = serde_json::json!(list);
    let out = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    std::fs::write(&p, ascii_json(&out)).map_err(|e| e.to_string())
}

/// Escape non-ASCII characters as \uXXXX so icons survive any editor or encoding.
fn ascii_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_ascii() {
            out.push(ch);
        } else {
            let mut buf = [0u16; 2];
            for u in ch.encode_utf16(&mut buf) {
                out += &format!("\\u{:04X}", u);
            }
        }
    }
    out
}
