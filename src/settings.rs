//! The settings window: simple switches, buttons and sliders for everything on the bar.
//! Drawn with the same engine as the pop-up. Every change is applied and saved right away.

use crate::config::{Config, Item};
use crate::gfx::{Color, Font, Painter, rect};
use crate::util::{parse_color, rgba, with_alpha};

pub const W: f32 = 1060.0;
pub const H: f32 = 664.0;
pub const TITLE_H: f32 = 48.0;
const M: f32 = 24.0; // side margin
const UI_FONT: &str = "Segoe UI Variable Text";
const ICON_FONT: &str = "Segoe Fluent Icons";

/// Everything that can be put on the bar.
struct Kind {
    kind: &'static str,
    name: &'static str,
    icon: &'static str,
    color: &'static str,
    warn: Option<f64>,
    crit: Option<f64>,
    styles: &'static [&'static str],
    right: bool,
}

const ALL: &[&str] = &["text", "graph", "bar", "ring"];
const TEXT: &[&str] = &["text"];
const LIMIT_STYLES: &[&str] = &["text", "full", "bar", "ring"];

const CATALOG: &[Kind] = &[
    Kind { kind: "cpu", name: "CPU usage", icon: "\u{E950}", color: "#FF8FB1", warn: Some(70.0), crit: Some(90.0), styles: ALL, right: false },
    Kind { kind: "cpu_freq", name: "CPU speed", icon: "\u{E945}", color: "#FFC94D", warn: None, crit: None, styles: TEXT, right: false },
    Kind { kind: "cpu_temp", name: "CPU temperature", icon: "\u{E9CA}", color: "#FF8059", warn: Some(80.0), crit: Some(95.0), styles: TEXT, right: false },
    Kind { kind: "board_temp", name: "Motherboard temp", icon: "\u{E964}", color: "#2FC7B3", warn: Some(70.0), crit: Some(85.0), styles: TEXT, right: false },
    Kind { kind: "cpu_power", name: "CPU power (W)", icon: "\u{E945}", color: "#FFC94D", warn: None, crit: None, styles: TEXT, right: false },
    Kind { kind: "ram", name: "Memory", icon: "logo:ram", color: "#FF7A66", warn: Some(80.0), crit: Some(92.0), styles: ALL, right: false },
    Kind { kind: "gpu", name: "Graphics", icon: "\u{E7F4}", color: "#5CCB7A", warn: Some(80.0), crit: Some(95.0), styles: ALL, right: false },
    Kind { kind: "disk", name: "Disk activity", icon: "\u{EC50}", color: "#F5A742", warn: Some(80.0), crit: Some(95.0), styles: ALL, right: false },
    Kind { kind: "net", name: "Network speed", icon: "\u{E8CB}", color: "#3CC4E6", warn: None, crit: None, styles: &["text", "graph"], right: false },
    Kind { kind: "battery", name: "Battery", icon: "\u{E83F}", color: "#6CCB5F", warn: Some(80.0), crit: Some(90.0), styles: &["text", "bar", "ring"], right: false },
    Kind { kind: "power_draw", name: "Battery power (W)", icon: "\u{E945}", color: "#6CCB5F", warn: None, crit: None, styles: TEXT, right: false },
    Kind { kind: "power", name: "Power mode", icon: "\u{EC4A}", color: "#FFB547", warn: None, crit: None, styles: TEXT, right: false },
    Kind { kind: "claude_limits", name: "Claude usage", icon: "logo:claude", color: "", warn: Some(70.0), crit: Some(90.0), styles: LIMIT_STYLES, right: false },
    Kind { kind: "codex_limits", name: "Codex usage", icon: "logo:openai", color: "", warn: Some(70.0), crit: Some(90.0), styles: LIMIT_STYLES, right: false },
    Kind { kind: "clock", name: "Clock", icon: "\u{E917}", color: "#9AA0A6", warn: None, crit: None, styles: TEXT, right: false },
    Kind { kind: "sep", name: "Divider line", icon: "", color: "", warn: None, crit: None, styles: TEXT, right: false },
];

const STYLE_NAMES: &[(&str, &str)] = &[("text", "Text"), ("graph", "Graph"), ("bar", "Bar"), ("ring", "Ring"), ("full", "Full")];
/// Claude / Codex usage: "5h 51% · 7d 42%", the long form with time left, or two mini bars.
const LIMIT_NAMES: &[(&str, &str)] = &[("text", "Short"), ("full", "Full"), ("bar", "Bars"), ("ring", "Rings")];
const PLACES: &[&str] = &["Left", "Right", "Stacked", "Join"];
/// Colours the icon button cycles through. "" = automatic (brand / text colour).
const PALETTE: &[&str] = &["#FF7A66", "#4FA8F7", "#A98BFA", "#5CCB7A", "#F5A742", "#FFC94D", "#2FC7B3", "#FF8059", "#FF8FB1", "#FFFFFF", ""];

fn kind_info(kind: &str) -> Option<&'static Kind> {
    CATALOG.iter().find(|k| k.kind == kind)
}

fn new_item(k: &Kind) -> Item {
    Item {
        kind: k.kind.into(),
        style: "text".into(),
        icon: if k.icon.is_empty() { None } else { Some(k.icon.into()) },
        color: if k.color.is_empty() { None } else { Some(k.color.into()) },
        warn: k.warn,
        crit: k.crit,
        text: if k.kind == "clock" { Some("%H:%M".into()) } else { None },
        side: if k.right { Some("right".into()) } else { None },
        ..Default::default()
    }
}

pub struct Row {
    pub item: Item,
    pub on: bool,
}

/// What the window is showing; the settings themselves live in `Config`.
pub struct State {
    pub tab: usize,
    pub rows: Vec<Row>,
    pub hover: Option<String>,
    pub drag: Option<String>,
    /// How far the item list is scrolled, and the row being dragged (tab 0).
    pub scroll: f32,
    pub reorder: Option<Reorder>,
    pub startup: bool,
    confirm_reset: bool,
    pub update: crate::update::State,
}

impl State {
    pub fn new(cfg: &Config, startup: bool) -> Self {
        let mut st = State { tab: 0, rows: Vec::new(), hover: None, drag: None, scroll: 0.0, reorder: None, startup, confirm_reset: false, update: crate::update::State::Idle };
        st.load(cfg);
        st
    }

    /// Rows = the items on the bar (in order), then everything else switched off.
    pub fn load(&mut self, cfg: &Config) {
        self.rows = cfg.items.iter().map(|it| Row { item: it.clone(), on: true }).collect();
        for k in CATALOG {
            if !cfg.items.iter().any(|it| it.kind == k.kind) {
                self.rows.push(Row { item: new_item(k), on: false });
            }
        }
    }

    /// The bar items to save. A stacked or joined item goes on the same bar as the item above it.
    pub fn items(&self) -> Vec<Item> {
        let mut out: Vec<Item> = Vec::new();
        for r in self.rows.iter().filter(|r| r.on) {
            let mut it = r.item.clone();
            if it.below || it.join {
                match out.last() {
                    Some(prev) if prev.kind != "sep" && it.kind != "sep" => it.side = prev.side.clone(),
                    _ => {
                        it.below = false;
                        it.join = false;
                    }
                }
            }
            out.push(it);
        }
        out
    }
}

/// What the window should do after a click.
pub enum Act {
    None,
    Redraw,
    Save,
    Startup,
    OpenFile,
    Reset,
    Close,
}

// ------------------------------------------------------------------ settings tables

struct Slider {
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    min: f32,
    max: f32,
    step: f32,
}

const SLIDERS: &[Slider] = &[
    Slider { key: "offset", label: "Distance from edge", hint: "How far the main bar sits from the edge of the taskbar", min: 0.0, max: 800.0, step: 2.0 },
    Slider { key: "right_offset", label: "Usage bar gap from tray", hint: "Space between the Claude / Codex bar and the tray icons", min: 0.0, max: 400.0, step: 2.0 },
    Slider { key: "font_size", label: "Text size", hint: "Size of the numbers on the bar", min: 9.0, max: 20.0, step: 0.5 },
    Slider { key: "icon_size", label: "Icon size", hint: "Size of the icons on the bar", min: 9.0, max: 24.0, step: 0.5 },
    Slider { key: "item_spacing", label: "Space between items", hint: "Gap between one item and the next", min: 0.0, max: 40.0, step: 1.0 },
    Slider { key: "graph_width", label: "Bar and graph length", hint: "Length of the usage bars and graphs on the bar. Shorter = a narrower bar", min: 12.0, max: 80.0, step: 1.0 },
    Slider { key: "stack_scale", label: "Two-line text size", hint: "Text size of stacked items (100% = same as the rest)", min: 60.0, max: 120.0, step: 5.0 },
];

fn slider_get(cfg: &Config, key: &str) -> f32 {
    let b = &cfg.bar;
    match key {
        "offset" => b.offset,
        "right_offset" => b.right_offset,
        "font_size" => b.font_size,
        "icon_size" => b.icon_size,
        "item_spacing" => b.item_spacing,
        "stack_scale" => b.stack_scale * 100.0,
        "graph_width" => b.graph_width,
        _ => 0.0,
    }
}

fn slider_text(key: &str, v: f32) -> String {
    match key {
        "stack_scale" => format!("{v:.0}%"),
        "font_size" | "icon_size" => format!("{v:.1}"),
        _ => format!("{v:.0} px"),
    }
}

/// Set a slider from a 0..1 position. Returns true if the value changed.
pub fn slide(cfg: &mut Config, key: &str, frac: f32) -> bool {
    let Some(s) = SLIDERS.iter().find(|s| s.key == key) else { return false };
    let v = s.min + (s.max - s.min) * frac.clamp(0.0, 1.0);
    let v = ((v / s.step).round() * s.step).clamp(s.min, s.max);
    if (slider_get(cfg, key) - v).abs() < 0.001 {
        return false;
    }
    let b = &mut cfg.bar;
    match key {
        "offset" => b.offset = v,
        "right_offset" => b.right_offset = v,
        "font_size" => b.font_size = v,
        "icon_size" => b.icon_size = v,
        "item_spacing" => b.item_spacing = v,
        "stack_scale" => b.stack_scale = v / 100.0,
        "graph_width" => b.graph_width = v,
        _ => {}
    }
    true
}

struct Choice {
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    options: &'static [&'static str],
}

const LOOK_CHOICES: &[Choice] = &[
    Choice { key: "anchor", label: "Main bar position", hint: "Where the hardware bar starts", options: &["Left side", "Next to tray"] },
    Choice { key: "weight", label: "Text style", hint: "Normal or bold numbers", options: &["Normal", "Bold"] },
    Choice { key: "icons", label: "Icon style", hint: "3D colour icons, flat ones in one colour, or the classic Windows icons", options: &["3D", "Flat", "Classic"] },
    Choice { key: "bg", label: "Background", hint: "A see-through pill behind the bar", options: &["None", "Dark", "Light"] },
];

const MORE_CHOICES: &[Choice] = &[
    Choice { key: "trigger", label: "Overview opens on", hint: "Open the details panel by hovering or by clicking the bar", options: &["Hover", "Click"] },
    Choice { key: "theme", label: "Overview colours", hint: "Auto follows Windows light / dark mode", options: &["Auto", "Dark", "Light"] },
    Choice { key: "refresh", label: "Update speed", hint: "How often the numbers change. Slower uses a little less power", options: &["0.5 s", "1 s", "2 s"] },
];

const BACKGROUNDS: &[&str] = &["#00000001", "#00000080", "#FFFFFF66"];

fn choice_get(cfg: &Config, key: &str) -> Option<usize> {
    match key {
        "anchor" => Some(if cfg.bar.anchor == "right" { 1 } else { 0 }),
        "weight" => Some(if cfg.bar.font_weight >= 600 { 1 } else { 0 }),
        "bg" => BACKGROUNDS.iter().position(|b| b.eq_ignore_ascii_case(&cfg.bar.background)),
        "icons" => Some(match cfg.bar.icon_style.as_str() {
            "flat" => 1,
            "classic" => 2,
            _ => 0,
        }),
        "trigger" => Some(if cfg.popup.trigger == "click" { 1 } else { 0 }),
        "theme" => Some(match cfg.popup.theme.as_str() {
            "dark" => 1,
            "light" => 2,
            _ => 0,
        }),
        "refresh" => [500, 1000, 2000].iter().position(|v| *v == cfg.bar.refresh_ms),
        _ => None,
    }
}

fn choice_set(cfg: &mut Config, key: &str, j: usize) {
    match key {
        "anchor" => cfg.bar.anchor = ["left", "right"][j.min(1)].into(),
        "weight" => cfg.bar.font_weight = [400, 600][j.min(1)],
        "bg" => cfg.bar.background = BACKGROUNDS[j.min(2)].into(),
        "icons" => cfg.bar.icon_style = ["3d", "flat", "classic"][j.min(2)].into(),
        "trigger" => cfg.popup.trigger = ["hover", "click"][j.min(1)].into(),
        "theme" => cfg.popup.theme = ["auto", "dark", "light"][j.min(2)].into(),
        "refresh" => cfg.bar.refresh_ms = [500, 1000, 2000][j.min(2)],
        _ => {}
    }
}

struct Switch {
    key: &'static str,
    label: &'static str,
    hint: &'static str,
}

const LOOK_SWITCHES: &[Switch] = &[
    Switch { key: "fullscreen", label: "Hide during fullscreen", hint: "Hide the bar while a game or fullscreen video plays" },
    Switch { key: "anim", label: "Animate the CPU brain", hint: "Signals run through the brain, faster when the CPU is busy. Off = a still icon and a little less CPU" },
];
const MORE_SWITCHES: &[Switch] = &[
    Switch { key: "claude_live", label: "Live Claude usage", hint: "Check Claude's plan usage online once a minute" },
    Switch { key: "codex_live", label: "Live Codex usage", hint: "Check Codex's plan usage online once a minute" },
    Switch { key: "startup", label: "Start with Windows", hint: "Open InfoBar automatically when you sign in" },
];

fn switch_get(cfg: &Config, st: &State, key: &str) -> bool {
    match key {
        "fullscreen" => cfg.bar.hide_on_fullscreen,
        "anim" => cfg.bar.animate_cpu,
        "claude_live" => cfg.claude.live,
        "codex_live" => cfg.codex.live,
        "startup" => st.startup,
        _ => false,
    }
}

// ------------------------------------------------------------------ clicks

pub fn click(id: &str, cfg: &mut Config, st: &mut State) -> Act {
    let was_confirm = std::mem::take(&mut st.confirm_reset);
    let parts: Vec<&str> = id.split(':').collect();
    match parts.as_slice() {
        ["close"] => Act::Close,
        ["tab", n] => {
            st.tab = n.parse().unwrap_or(0);
            Act::Redraw
        }
        ["row", i, what, rest @ ..] => {
            let Ok(i) = i.parse::<usize>() else { return Act::None };
            if i >= st.rows.len() {
                return Act::None;
            }
            match (*what, rest) {
                ("on", _) if st.rows[i].on => st.rows[i].on = false,
                ("on", _) => add_row(st, i),
                ("place", [j]) => {
                    let it = &mut st.rows[i].item;
                    match *j {
                        "0" => {
                            it.side = None;
                            it.below = false;
                            it.join = false;
                        }
                        "1" => {
                            it.side = Some("right".into());
                            it.below = false;
                            it.join = false;
                        }
                        "2" => {
                            it.below = true;
                            it.join = false;
                        }
                        _ => {
                            it.join = true;
                            it.below = false;
                        }
                    }
                    st.rows[i].on = true;
                }
                ("style", [j]) => {
                    let styles = kind_info(&st.rows[i].item.kind).map_or(TEXT, |k| k.styles);
                    if let Some(s) = j.parse::<usize>().ok().and_then(|j| styles.get(j)) {
                        st.rows[i].item.style = s.to_string();
                    }
                }
                ("week", _) => st.rows[i].item.hide_week = !st.rows[i].item.hide_week,
                ("color", _) => {
                    let it = &mut st.rows[i].item;
                    let cur = it.color.clone().unwrap_or_default();
                    let pos = PALETTE.iter().position(|c| c.eq_ignore_ascii_case(&cur)).map_or(0, |p| (p + 1) % PALETTE.len());
                    it.color = if PALETTE[pos].is_empty() { None } else { Some(PALETTE[pos].into()) };
                }
                _ => return Act::None,
            }
            Act::Save
        }
        ["seg", key, j] => {
            choice_set(cfg, key, j.parse().unwrap_or(0));
            Act::Save
        }
        ["tog", "startup"] => {
            st.startup = !st.startup;
            Act::Startup
        }
        ["tog", key] => {
            match *key {
                "fullscreen" => cfg.bar.hide_on_fullscreen = !cfg.bar.hide_on_fullscreen,
                "anim" => cfg.bar.animate_cpu = !cfg.bar.animate_cpu,
                "claude_live" => cfg.claude.live = !cfg.claude.live,
                "codex_live" => cfg.codex.live = !cfg.codex.live,
                _ => return Act::None,
            }
            Act::Save
        }
        ["btn", "file"] => Act::OpenFile,
        ["btn", "addsep"] => {
            let sep = kind_info("sep").map(new_item);
            if let Some(item) = sep {
                st.rows.push(Row { item, on: false });
                add_row(st, st.rows.len() - 1);
            }
            Act::Save
        }
        ["btn", "update"] => {
            use crate::update::State as U;
            st.update = match st.update {
                U::Available(_) => crate::update::install(),
                U::Installing => U::Installing,
                _ => crate::update::check(),
            };
            Act::Redraw
        }
        ["btn", "reset"] => {
            if was_confirm {
                Act::Reset
            } else {
                st.confirm_reset = true;
                Act::Redraw
            }
        }
        _ => {
            if was_confirm {
                Act::Redraw
            } else {
                Act::None
            }
        }
    }
}

/// Short help for whatever the mouse is over (shown at the bottom of the window).
fn hint(id: &str, st: &State) -> Option<&'static str> {
    let p: Vec<&str> = id.split(':').collect();
    match p.as_slice() {
        ["row", i, "on"] => {
            let on = i.parse::<usize>().ok().and_then(|i| st.rows.get(i)).is_some_and(|r| r.on);
            Some(if on { "Take this item off the bar" } else { "Adds this item at the end of the bar; then drag it into place" })
        }
        ["row", _, "color"] => Some("Click the icon to change its colour"),
        ["row", _, "place", _] => Some("Left = main bar · Right = next to the tray · Stacked = under the item above · Join = after the item above, as \"A / B\""),
        ["row", i, "style", _] if i.parse::<usize>().ok().and_then(|i| st.rows.get(i)).is_some_and(|r| r.item.kind.ends_with("_limits")) => {
            Some("Short = 5h 51% · 7d 42%  ·  Full = with time left  ·  Bars = two mini bars")
        }
        ["row", _, "week", _] => Some("Show or hide the 7-day limit (the 5-hour one always shows)"),
        ["row", _, "style", _] => Some("Text = number only · Graph = mini history chart · Bar = progress bar · Ring = round gauge"),
        ["row", _, "grip"] => Some("Drag to move this item earlier or later on the bar"),
        ["sld", key] => SLIDERS.iter().find(|s| s.key == *key).map(|s| s.hint),
        ["seg", key, _] => LOOK_CHOICES.iter().chain(MORE_CHOICES).find(|c| c.key == *key).map(|c| c.hint),
        ["tog", key] => LOOK_SWITCHES.iter().chain(MORE_SWITCHES).find(|s| s.key == *key).map(|s| s.hint),
        ["btn", "file"] => Some("For advanced options: opens config.json in your editor"),
        ["btn", "addsep"] => Some("Adds a divider line at the end of the bar; drag it to where a group should start"),
        ["btn", "update"] => Some("Looks for a newer version in the InfoBar project folder and installs it"),
        ["btn", "reset"] => Some("Puts every setting back to how it was at the start"),
        _ => None,
    }
}

// ------------------------------------------------------------------ drawing

#[derive(Clone, Copy)]
struct Th {
    bg: Color,
    card: Color,
    hover: Color,
    text: Color,
    dim: Color,
    faint: Color,
    accent: Color,
    on_accent: Color,
    track: Color,
}

fn theme(dark: bool) -> Th {
    if dark {
        Th {
            bg: rgba(32, 32, 35, 1.0),
            card: rgba(255, 255, 255, 0.05),
            hover: rgba(255, 255, 255, 0.10),
            text: rgba(255, 255, 255, 0.95),
            dim: rgba(255, 255, 255, 0.58),
            faint: rgba(255, 255, 255, 0.09),
            accent: rgba(76, 194, 255, 1.0),
            on_accent: rgba(0, 0, 0, 0.9),
            track: rgba(255, 255, 255, 0.16),
        }
    } else {
        Th {
            bg: rgba(249, 249, 251, 1.0),
            card: rgba(0, 0, 0, 0.045),
            hover: rgba(0, 0, 0, 0.08),
            text: rgba(0, 0, 0, 0.9),
            dim: rgba(0, 0, 0, 0.55),
            faint: rgba(0, 0, 0, 0.09),
            accent: rgba(0, 103, 192, 1.0),
            on_accent: rgba(255, 255, 255, 1.0),
            track: rgba(0, 0, 0, 0.16),
        }
    }
}

type Hits = Vec<(String, [f32; 4])>;

struct Ui<'a, 'b> {
    p: &'a mut Painter<'b>,
    th: Th,
    hits: Hits,
    hover: Option<&'a str>,
}

impl Ui<'_, '_> {
    fn hit(&mut self, id: String, r: [f32; 4]) -> bool {
        let over = self.hover == Some(id.as_str());
        self.hits.push((id, r));
        over
    }

    fn font(size: f32, weight: u32) -> Font<'static> {
        Font { family: UI_FONT, size, weight }
    }

    fn text_c(&mut self, s: &str, f: &Font, cx: f32, cy: f32, c: Color) {
        let w = self.p.measure(s, f).0;
        self.p.text(s, f, (cx - w / 2.0).round(), cy, c);
    }

    fn toggle(&mut self, id: String, x: f32, cy: f32, on: bool) {
        let r = rect(x, cy - 10.0, x + 40.0, cy + 10.0);
        let over = self.hit(id, [x - 4.0, cy - 14.0, x + 44.0, cy + 14.0]);
        if on {
            self.p.fill(r, 10.0, self.th.accent);
            self.p.fill(rect(x + 24.0, cy - 6.0, x + 36.0, cy + 6.0), 6.0, self.th.on_accent);
        } else {
            if over {
                self.p.fill(r, 10.0, self.th.hover);
            }
            self.p.stroke(r, 10.0, self.th.dim, 1.2);
            self.p.fill(rect(x + 5.0, cy - 5.0, x + 15.0, cy + 5.0), 5.0, self.th.dim);
        }
    }

    /// A row of buttons, one selected. Returns the total width.
    fn seg(&mut self, id: &str, x: f32, cy: f32, w_each: f32, opts: &[&str], sel: Option<usize>, dim: bool) -> f32 {
        let n = opts.len() as f32;
        self.p.fill(rect(x, cy - 15.0, x + w_each * n, cy + 15.0), 7.0, self.th.card);
        let f = Self::font(12.5, 400);
        for (j, o) in opts.iter().enumerate() {
            let l = x + j as f32 * w_each;
            let r = rect(l + 3.0, cy - 12.0, l + w_each - 3.0, cy + 12.0);
            let over = self.hit(format!("{id}:{j}"), [l, cy - 15.0, l + w_each, cy + 15.0]);
            let col = if sel == Some(j) {
                let a = if dim { with_alpha(self.th.accent, 0.45) } else { self.th.accent };
                self.p.fill(r, 5.0, a);
                self.th.on_accent
            } else {
                if over {
                    self.p.fill(r, 5.0, self.th.hover);
                }
                if dim { self.th.dim } else { self.th.text }
            };
            self.text_c(o, &f, l + w_each / 2.0, cy, col);
        }
        w_each * n
    }

    fn slider(&mut self, id: String, x0: f32, x1: f32, cy: f32, frac: f32) {
        let over = self.hit(id, [x0 - 10.0, cy - 14.0, x1 + 10.0, cy + 14.0]);
        let kx = x0 + (x1 - x0) * frac.clamp(0.0, 1.0);
        self.p.fill(rect(x0, cy - 2.0, x1, cy + 2.0), 2.0, self.th.track);
        self.p.fill(rect(x0, cy - 2.0, kx, cy + 2.0), 2.0, self.th.accent);
        let k = if over { 9.0 } else { 8.0 };
        self.p.fill(rect(kx - k, cy - k, kx + k, cy + k), k, self.th.accent);
        self.p.fill(rect(kx - 3.5, cy - 3.5, kx + 3.5, cy + 3.5), 3.5, self.th.bg);
    }

    fn button(&mut self, id: &str, label: &str, x: f32, cy: f32, w: f32, danger: bool) {
        let over = self.hit(id.into(), [x, cy - 16.0, x + w, cy + 16.0]);
        let r = rect(x, cy - 16.0, x + w, cy + 16.0);
        if danger {
            let red = rgba(232, 72, 72, 1.0);
            self.p.fill(r, 6.0, if over { red } else { with_alpha(red, 0.85) });
            self.text_c(label, &Self::font(12.5, 600), x + w / 2.0, cy, rgba(255, 255, 255, 1.0));
        } else {
            self.p.fill(r, 6.0, if over { self.th.hover } else { self.th.card });
            self.p.stroke(r, 6.0, self.th.faint, 1.0);
            self.text_c(label, &Self::font(12.5, 400), x + w / 2.0, cy, self.th.text);
        }
    }
}

/// Draw the whole window (W x H DIPs). Returns the clickable areas.
// ------------------------------------------------------------------ item list (tab 0)

const ROW_H: f32 = 36.0;
/// Right edge of the item list; the "Add to the bar" panel sits to its right.
const LIST_R: f32 = 766.0;
const PANEL_L: f32 = 800.0;
/// A divider row: a labelled line between two group cards.
const SEP_H: f32 = 40.0;

/// A row being dragged to a new place.
#[derive(Clone, Copy)]
pub struct Reorder {
    pub from: usize,
    /// Mouse y, and where in the row it grabbed (DIPs).
    pub y: f32,
    pub grab: f32,
}

fn row_h(r: &Row) -> f32 {
    if r.item.kind == "sep" { SEP_H } else { ROW_H }
}

/// Visible part of the list (top, bottom), in DIPs.
pub fn list_view() -> (f32, f32) {
    (TITLE_H + 22.0 + 30.0 + 34.0, H - 50.0)
}

/// Indexes of the rows that are on the bar, in bar order.
fn on_rows(st: &State) -> Vec<usize> {
    (0..st.rows.len()).filter(|&i| st.rows[i].on).collect()
}

fn content_h(st: &State) -> f32 {
    on_rows(st).into_iter().map(|i| row_h(&st.rows[i])).sum::<f32>() + 8.0
}

/// Scroll the list; true if it moved.
pub fn scroll_by(st: &mut State, dy: f32) -> bool {
    let (v0, v1) = list_view();
    let max = (content_h(st) - (v1 - v0)).max(0.0);
    let s = (st.scroll + dy).clamp(0.0, max);
    let moved = (s - st.scroll).abs() > 0.1;
    st.scroll = s;
    moved
}

/// Where the dragged row would land: its index among the other rows.
fn drop_index(st: &State) -> Option<usize> {
    let d = st.reorder?;
    let centre = d.y - d.grab + row_h(&st.rows[d.from]) / 2.0 + st.scroll;
    let mut y = list_view().0;
    let mut n = 0;
    for i in on_rows(st) {
        if i == d.from {
            continue;
        }
        let h = row_h(&st.rows[i]);
        if y + h / 2.0 < centre {
            n += 1;
        }
        y += h;
    }
    Some(n)
}

/// The rows from top to bottom as (row, top y in list space, height).
/// While dragging, the dragged row is left out and None marks the gap where it will land.
fn layout(st: &State) -> Vec<(Option<usize>, f32, f32)> {
    let mut order: Vec<Option<usize>> = on_rows(st).into_iter().map(Some).collect();
    if let (Some(d), Some(t)) = (st.reorder, drop_index(st)) {
        order.retain(|o| *o != Some(d.from));
        order.insert(t.min(order.len()), None);
    }
    let mut y = list_view().0;
    order
        .into_iter()
        .map(|o| {
            let i = o.or(st.reorder.map(|d| d.from)).unwrap_or(0);
            let h = row_h(&st.rows[i]);
            let e = (o, y, h);
            y += h;
            e
        })
        .collect()
}

/// Runs of items between dividers, as (first, last) indexes into the layout.
fn groups(st: &State, lay: &[(Option<usize>, f32, f32)]) -> Vec<(usize, usize)> {
    let is_sep = |o: Option<usize>| {
        let i = o.or(st.reorder.map(|d| d.from)).unwrap_or(0);
        st.rows[i].item.kind == "sep"
    };
    let mut out = Vec::new();
    let mut start = None;
    for (k, e) in lay.iter().enumerate() {
        if is_sep(e.0) {
            if let Some(a) = start.take() {
                out.push((a, k - 1));
            }
        } else if start.is_none() {
            start = Some(k);
        }
    }
    if let Some(a) = start {
        out.push((a, lay.len() - 1));
    }
    out
}

/// Drop the dragged row where it was let go. True if the order changed.
pub fn drop_row(st: &mut State) -> bool {
    let t = drop_index(st);
    let Some(d) = st.reorder.take() else { return false };
    let Some(t) = t else { return false };
    let on = on_rows(st);
    if on.iter().position(|&i| i == d.from) == Some(t) {
        return false;
    }
    let others: Vec<usize> = on.into_iter().filter(|&i| i != d.from).collect();
    let r = st.rows.remove(d.from);
    let adj = |i: usize| if i > d.from { i - 1 } else { i };
    let at = if t < others.len() { adj(others[t]) } else { others.last().map_or(0, |&i| adj(i) + 1) };
    st.rows.insert(at.min(st.rows.len()), r);
    true
}

/// Put a row back on the bar, at its end (just after the last item that is on).
fn add_row(st: &mut State, i: usize) {
    let mut r = st.rows.remove(i);
    r.on = true;
    let at = st.rows.iter().rposition(|r| r.on).map_or(0, |j| j + 1);
    st.rows.insert(at, r);
}

/// Right side of tab 0: everything that is not on the bar, one click to add.
fn add_panel(ui: &mut Ui, cfg: &Config, st: &State, dark: bool) {
    let th = ui.th;
    let body = Ui::font(13.0, 400);
    let bold = Ui::font(13.0, 600);
    let small = Ui::font(11.5, 400);
    let (v0, v1) = list_view();
    let (l, r) = (PANEL_L, W - M);
    ui.p.fill(rect(l - 12.0, v0, r + 10.0, v1), 8.0, with_alpha(th.card, 0.8));
    ui.p.stroke(rect(l - 11.5, v0 + 0.5, r + 9.5, v1 - 0.5), 8.0, th.faint, 1.0);
    ui.p.text("Add to the bar", &bold, l, v0 + 20.0, th.text);
    ui.p.text("Click one; it goes to the end. Then drag it.", &small, l, v0 + 40.0, th.dim);
    let mut y = v0 + 56.0;
    let rh = 34.0;
    for (i, row) in st.rows.iter().enumerate() {
        if row.on || row.item.kind == "sep" || y + rh > v1 - 52.0 {
            continue;
        }
        let it = &row.item;
        let cy = y + rh / 2.0;
        let over = ui.hit(format!("row:{i}:on"), [l - 6.0, y, r + 4.0, y + rh]);
        if over {
            ui.p.fill(rect(l - 6.0, y + 2.0, r + 4.0, y + rh - 2.0), 6.0, th.hover);
        }
        let col = it.color.as_deref().and_then(parse_color).unwrap_or(th.text);
        let icon = it.icon.as_deref().unwrap_or("");
        if !crate::ui::icon_preview(ui.p, &it.kind, icon, &cfg.bar.icon_style, dark, l, cy - 9.0, 18.0, col, true) {
            if let Some(name) = icon.strip_prefix("logo:") {
                ui.p.logo(name, l, cy - 9.0, 18.0, col);
            } else if !icon.is_empty() {
                ui.p.text(icon, &Font { family: ICON_FONT, size: 15.0, weight: 400 }, l, cy, col);
            }
        }
        let name = kind_info(&it.kind).map(|k| k.name.to_string()).unwrap_or_else(|| it.kind.replace('_', " "));
        ui.p.text(&name, &body, l + 34.0, cy, th.text);
        // a "+" that turns into "Add" under the mouse
        let fi = Font { family: ICON_FONT, size: 12.0, weight: 400 };
        if over {
            ui.p.fill(rect(r - 52.0, cy - 12.0, r, cy + 12.0), 6.0, th.accent);
            ui.text_c("Add", &Ui::font(12.0, 600), r - 26.0, cy, th.on_accent);
        } else {
            ui.text_c("\u{E710}", &fi, r - 12.0, cy, th.dim);
        }
        y += rh;
    }
    if y == v0 + 56.0 {
        ui.p.text("Everything is on the bar.", &body, l, y + 14.0, th.dim);
    }
    ui.button("btn:addsep", "+  Add a divider", l, v1 - 28.0, r - l, false);
}

/// Six dots: the handle you drag a row by.
fn grip(ui: &mut Ui, x: f32, cy: f32, c: Color) {
    for (dx, dy) in [(0.0, -5.0), (5.0, -5.0), (0.0, 0.0), (5.0, 0.0), (0.0, 5.0), (5.0, 5.0)] {
        ui.p.fill(rect(x + dx - 1.3, cy + dy - 1.3, x + dx + 1.3, cy + dy + 1.3), 1.3, c);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_row(ui: &mut Ui, cfg: &Config, st: &State, i: usize, ry: f32, h: f32, dark: bool) {
    let th = ui.th;
    let body = Ui::font(13.0, 400);
    let small = Ui::font(11.5, 400);
    let icons = Font { family: ICON_FONT, size: 16.0, weight: 400 };
    let r = &st.rows[i];
    let it = &r.item;
    let cy = ry + h / 2.0;
    let gid = format!("row:{i}:grip");
    // the handle, and the name next to it, pick the row up
    let over = ui.hit(gid.clone(), [M - 12.0, ry, M + 14.0, ry + h]) | ui.hit(gid, [M + 106.0, ry, 262.0, ry + h]);
    let lifted = st.reorder.is_some_and(|d| d.from == i);
    if over && !lifted {
        ui.p.fill(rect(M - 8.0, ry + 3.0, LIST_R + 8.0, ry + h - 3.0), 6.0, th.hover);
    }
    grip(ui, M - 4.0, cy, if over || lifted { th.text } else { th.faint });
    ui.toggle(format!("row:{i}:on"), M + 20.0, cy, r.on);
    let place = if it.join { 3 } else if it.below { 2 } else if it.side.as_deref() == Some("right") { 1 } else { 0 };
    if it.kind == "sep" {
        // a divider: a labelled line that splits the bar into groups
        let line = with_alpha(th.dim, if r.on { 0.55 } else { 0.25 });
        ui.p.text("Divider", &small, M + 112.0, cy, if r.on { th.dim } else { th.faint });
        let lw = ui.p.measure("Divider", &small).0;
        ui.p.line(M + 76.0, cy, M + 104.0, cy, line, 1.0);
        ui.p.line(M + 120.0 + lw, cy, 262.0, cy, line, 1.0);
        ui.seg(&format!("row:{i}:place"), 272.0, cy, 62.0, &PLACES[..2], Some(place), !r.on);
        ui.p.line(272.0 + 124.0 + 10.0, cy, LIST_R, cy, line, 1.0);
        return;
    }
    let info = kind_info(&it.kind);
    // icon (click to change colour)
    let ix = M + 74.0;
    let col = it.color.as_deref().and_then(parse_color);
    let over = ui.hit(format!("row:{i}:color"), [ix - 6.0, cy - 15.0, ix + 26.0, cy + 15.0]);
    if over {
        ui.p.fill(rect(ix - 6.0, cy - 15.0, ix + 26.0, cy + 15.0), 6.0, th.hover);
    }
    let fade = |c: Color| if r.on { c } else { with_alpha(c, 0.45) };
    let c3 = col.unwrap_or(th.text);
    let shown = crate::ui::icon_preview(ui.p, &it.kind, it.icon.as_deref().unwrap_or(""), &cfg.bar.icon_style, dark, ix - 1.0, cy - 10.0, 20.0, c3, r.on);
    if !shown {
        match it.icon.as_deref() {
            Some(ic) if ic.starts_with("logo:") => {
                let name = &ic[5..];
                let c = col.or_else(|| crate::logo::brand_color(name)).unwrap_or(th.text);
                ui.p.logo(name, ix, cy - 9.0, 18.0, fade(c));
            }
            Some(ic) if !ic.is_empty() => {
                ui.p.text(ic, &icons, ix, cy, fade(c3));
            }
            _ => {
                ui.p.line(ix + 9.5, cy - 8.0, ix + 9.5, cy + 8.0, fade(th.dim), 1.5);
            }
        }
    }
    let name = info.map(|k| k.name.to_string()).unwrap_or_else(|| it.kind.replace('_', " "));
    ui.p.text(&name, &body, M + 112.0, cy, if r.on { th.text } else { th.dim });
    // where
    ui.seg(&format!("row:{i}:place"), 272.0, cy, 62.0, PLACES, Some(place), !r.on);
    // style
    let styles = info.map_or(TEXT, |k| k.styles);
    if styles.len() > 1 {
        let table = if it.kind.ends_with("_limits") { LIMIT_NAMES } else { STYLE_NAMES };
        let names: Vec<&str> = styles.iter().map(|s| table.iter().find(|n| n.0 == *s).map_or(*s, |n| n.1)).collect();
        let sel = styles.iter().position(|s| *s == it.style).or(Some(0));
        if it.kind.ends_with("_limits") {
            // narrower, to make room for the 7-day switch
            ui.seg(&format!("row:{i}:style"), 536.0, cy, 44.0, &names, sel, !r.on);
            ui.seg(&format!("row:{i}:week"), 718.0, cy, 44.0, &["7d"], (!it.hide_week).then_some(0), !r.on);
        } else {
            ui.seg(&format!("row:{i}:style"), 536.0, cy, 54.0, &names, sel, !r.on);
        }
    }
}

pub fn draw(p: &mut Painter, cfg: &Config, st: &State, dark: bool) -> Hits {
    let mut ui = Ui { p, th: theme(dark), hits: Vec::new(), hover: st.hover.as_deref() };
    let th = theme(dark);
    let title = Ui::font(15.0, 600);
    let body = Ui::font(13.0, 400);
    let small = Ui::font(11.5, 400);

    // window
    ui.p.fill(rect(0.0, 0.0, W, H), 8.0, th.bg);
    ui.p.stroke(rect(0.5, 0.5, W - 0.5, H - 0.5), 8.0, th.faint, 1.0);

    // title bar
    ui.p.text("InfoBar settings", &title, M, TITLE_H / 2.0, th.text);
    let over = ui.hit("close".into(), [W - 48.0, 0.0, W, TITLE_H]);
    if over {
        ui.p.fill(rect(W - 48.0, 1.0, W - 1.0, TITLE_H), 0.0, rgba(232, 17, 35, 1.0));
    }
    let xcol = if over { rgba(255, 255, 255, 1.0) } else { th.dim };
    let cf = Font { family: ICON_FONT, size: 11.0, weight: 400 };
    ui.text_c("\u{E8BB}", &cf, W - 24.0, TITLE_H / 2.0, xcol);

    // tabs
    let tabs = ["What to show", "Look & position", "More"];
    let tf = Ui::font(13.0, 600);
    let mut x = M;
    let ty = TITLE_H + 22.0;
    for (i, t) in tabs.iter().enumerate() {
        let w = ui.p.measure(t, &tf).0 + 28.0;
        let over = ui.hit(format!("tab:{i}"), [x, ty - 16.0, x + w, ty + 16.0]);
        let r = rect(x, ty - 16.0, x + w, ty + 16.0);
        if st.tab == i {
            ui.p.fill(r, 8.0, th.card);
            ui.p.fill(rect(x + w / 2.0 - 10.0, ty + 12.0, x + w / 2.0 + 10.0, ty + 15.0), 1.5, th.accent);
        } else if over {
            ui.p.fill(r, 8.0, th.hover);
        }
        let col = if st.tab == i { th.text } else { th.dim };
        ui.text_c(t, &tf, x + w / 2.0, ty, col);
        x += w + 6.0;
    }
    let top = ty + 30.0;
    ui.p.fill(rect(M, top - 1.0, W - M, top), 0.0, th.faint);

    match st.tab {
        0 => {
            ui.p.text("On your bar · drag a row by its handle to change the order. Dividers split the bar into groups.", &small, M, top + 16.0, th.dim);
            let (v0, v1) = list_view();
            let lay = layout(st);
            ui.p.push_clip(rect(0.0, v0, LIST_R + 14.0, v1));
            // one card per group: the items between two dividers
            for (a, b) in groups(st, &lay) {
                let (t, bt) = (lay[a].1 - st.scroll, lay[b].1 + lay[b].2 - st.scroll);
                if bt < v0 || t > v1 {
                    continue;
                }
                ui.p.fill(rect(M - 10.0, t, LIST_R + 10.0, bt), 8.0, with_alpha(th.card, 0.8));
                ui.p.stroke(rect(M - 9.5, t + 0.5, LIST_R + 9.5, bt - 0.5), 8.0, th.faint, 1.0);
            }
            for &(slot, y0, h) in &lay {
                let ry = y0 - st.scroll;
                if ry + h < v0 || ry > v1 {
                    continue;
                }
                match slot {
                    Some(i) => draw_row(&mut ui, cfg, st, i, ry, h, dark),
                    // where the dragged row will land
                    None => {
                        ui.p.fill(rect(M - 6.0, ry + 3.0, LIST_R + 6.0, ry + h - 3.0), 6.0, with_alpha(th.accent, 0.12));
                        ui.p.stroke(rect(M - 6.0, ry + 3.0, LIST_R + 6.0, ry + h - 3.0), 6.0, with_alpha(th.accent, 0.7), 1.2);
                    }
                }
            }
            ui.p.pop_clip();
            // rows cut off at the edges can't be clicked
            ui.hits.retain(|(id, r)| {
                let cy = (r[1] + r[3]) / 2.0;
                !id.starts_with("row:") || (cy >= v0 && cy <= v1)
            });
            // the row being dragged floats under the mouse, lifted with a shadow
            if let Some(d) = st.reorder {
                let h = row_h(&st.rows[d.from]);
                let ry = (d.y - d.grab).clamp(v0 - h / 2.0, v1 - h / 2.0);
                let n = ui.hits.len();
                ui.p.fill(rect(M - 8.0, ry + 4.0, LIST_R + 8.0, ry + h + 6.0), 9.0, rgba(0, 0, 0, 0.28));
                ui.p.fill(rect(M - 10.0, ry, LIST_R + 10.0, ry + h), 8.0, th.bg);
                ui.p.fill(rect(M - 10.0, ry, LIST_R + 10.0, ry + h), 8.0, th.card);
                ui.p.stroke(rect(M - 9.5, ry + 0.5, LIST_R + 9.5, ry + h - 0.5), 8.0, th.accent, 1.5);
                draw_row(&mut ui, cfg, st, d.from, ry, h, dark);
                ui.hits.truncate(n);
            }
            add_panel(&mut ui, cfg, st, dark);
            // scroll bar, when the list is taller than the window
            let (total, view) = (content_h(st), v1 - v0);
            if total > view {
                let len = (view * view / total).max(30.0);
                let t = v0 + (view - len) * (st.scroll / (total - view)).clamp(0.0, 1.0);
                ui.p.fill(rect(LIST_R + 14.0, t, LIST_R + 18.0, t + len), 2.0, th.faint);
            }
        }
        1 => {
            // left: size and position; right: style
            let gap = 46.0;
            let head = Ui::font(13.0, 600);
            let (lx, cx, rx, rcx) = (M, 230.0, 576.0, 750.0);
            ui.p.text("Size and position", &head, lx, top + 28.0, th.dim);
            ui.p.text("Style", &head, rx, top + 28.0, th.dim);
            let mut y = top + 70.0;
            for c in LOOK_CHOICES.iter().take(1) {
                ui.p.text(c.label, &body, lx, y, th.text);
                ui.seg(&format!("seg:{}", c.key), cx, y, 120.0, c.options, choice_get(cfg, c.key), false);
                y += gap;
            }
            for s in SLIDERS {
                ui.p.text(s.label, &body, lx, y, th.text);
                let v = slider_get(cfg, s.key);
                let frac = (v - s.min) / (s.max - s.min);
                ui.slider(format!("sld:{}", s.key), cx + 8.0, 460.0, y, frac);
                ui.p.text_r(&slider_text(s.key, v), &body, 528.0, y, th.dim);
                y += gap;
            }
            ui.p.fill(rect(552.0, top + 16.0, 553.0, H - 60.0), 0.0, th.faint);
            let mut y = top + 70.0;
            for c in LOOK_CHOICES.iter().skip(1) {
                ui.p.text(c.label, &body, rx, y, th.text);
                ui.seg(&format!("seg:{}", c.key), rcx, y, 90.0, c.options, choice_get(cfg, c.key), false);
                y += gap;
            }
            for s in LOOK_SWITCHES {
                ui.p.text(s.label, &body, rx, y, th.text);
                ui.toggle(format!("tog:{}", s.key), rcx, y, switch_get(cfg, st, s.key));
                y += gap;
            }
        }
        _ => {
            let mut y = top + 34.0;
            let gap = 46.0;
            let cx = 300.0;
            for c in MORE_CHOICES {
                ui.p.text(c.label, &body, M, y, th.text);
                ui.seg(&format!("seg:{}", c.key), cx, y, 90.0, c.options, choice_get(cfg, c.key), false);
                y += gap;
            }
            for s in MORE_SWITCHES {
                ui.p.text(s.label, &body, M, y, th.text);
                ui.toggle(format!("tog:{}", s.key), cx, y, switch_get(cfg, st, s.key));
                y += gap;
            }
            y += 10.0;
            ui.p.fill(rect(M, y - 1.0, W - M, y), 0.0, th.faint);
            y += 34.0;
            // updates
            ui.p.text("Updates", &body, M, y, th.text);
            use crate::update::State as U;
            let (label, note, strong) = match &st.update {
                U::Idle => ("Check for updates", String::new(), false),
                U::UpToDate(n) => ("Check again", format!("Up to date · {n}"), false),
                U::Available(n) => ("Install update", format!("New version ready · {n}"), true),
                U::Installing => ("Installing…", "Restarts by itself in about 2 minutes.".to_string(), false),
                U::Failed(e) => ("Try again", format!("Could not update: {e}"), false),
            };
            if strong {
                let over = ui.hit("btn:update".into(), [cx, y - 16.0, cx + 170.0, y + 16.0]);
                let r = rect(cx, y - 16.0, cx + 170.0, y + 16.0);
                ui.p.fill(r, 6.0, if over { th.accent } else { with_alpha(th.accent, 0.88) });
                ui.text_c(label, &Ui::font(12.5, 600), cx + 85.0, y, th.on_accent);
            } else {
                ui.button("btn:update", label, cx, y, 170.0, false);
            }
            if !note.is_empty() {
                let col = if strong { th.text } else { th.dim };
                ui.p.text(&note, &small, cx + 184.0, y, col);
            }
            y += gap + 4.0;
            ui.p.text("Advanced", &body, M, y, th.text);
            ui.button("btn:file", "Open settings file", cx, y, 170.0, false);
            y += gap + 4.0;
            ui.p.text("Start over", &body, M, y, th.text);
            if st.confirm_reset {
                ui.button("btn:reset", "Click again to reset", cx, y, 170.0, true);
            } else {
                ui.button("btn:reset", "Reset to defaults", cx, y, 170.0, false);
            }
        }
    }

    // footer: help for whatever is under the mouse
    let fy = H - 24.0;
    ui.p.fill(rect(M, fy - 20.0, W - M, fy - 19.0), 0.0, th.faint);
    let msg = st.hover.as_deref().and_then(|h| hint(h, st)).unwrap_or("Changes are saved and shown on the bar right away.");
    ui.p.text(msg, &small, M, fy, th.dim);
    ui.hits
}
