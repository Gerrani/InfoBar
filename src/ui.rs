//! What the bar and the overview popup look like.

use crate::config::{Config, Item};
use crate::gfx::{Color, Font, Painter, rect};
use crate::sensors::Snapshot;
use crate::usage::{Limit, UsageData};
use crate::util::*;

pub struct Hist {
    pub cpu: Ring,
    pub ram: Ring,
    pub gpu: Ring,
    pub disk: Ring,
    pub down: Ring,
    pub up: Ring,
    /// CPU temperature (from the sensor helper).
    pub temp: Ring,
}

impl Hist {
    pub fn new(n: usize) -> Self {
        Self { cpu: Ring::new(n), ram: Ring::new(n), gpu: Ring::new(n), disk: Ring::new(n), down: Ring::new(n), up: Ring::new(n), temp: Ring::new(n) }
    }
    pub fn set_cap(&mut self, n: usize) {
        for r in [&mut self.cpu, &mut self.ram, &mut self.gpu, &mut self.disk, &mut self.down, &mut self.up, &mut self.temp] {
            r.set_cap(n);
        }
    }
    pub fn push(&mut self, s: &Snapshot) {
        self.cpu.push(s.cpu as f32);
        self.ram.push(s.ram_pct as f32);
        self.gpu.push(s.gpu.unwrap_or(0.0) as f32);
        self.disk.push(s.disk_busy as f32);
        self.down.push(s.net_down as f32);
        self.up.push(s.net_up as f32);
        self.temp.push(s.cpu_temp.unwrap_or(0.0) as f32);
    }
}

pub struct Ctx<'a> {
    pub cfg: &'a Config,
    pub snap: &'a Snapshot,
    pub hist: &'a Hist,
    pub usage: &'a UsageData,
    pub dark: bool,
    pub error: Option<&'a str>,
    pub now: i64,
    /// Clickable areas found while drawing: (id, left, top, right, bottom) in DIPs.
    pub hits: std::cell::RefCell<Vec<(String, [f32; 4])>>,
    /// Id of the area under the mouse (pop-up only), for hover details.
    pub hover: Option<String>,
    /// Apps using the most memory (pop-up only).
    pub apps: &'a [crate::procs::AppMem],
    /// "Free up memory" status line, e.g. "Freed 1.2 GB".
    pub boost: Option<String>,
    /// App waiting for a second click to close.
    pub confirm: Option<&'a str>,
    /// The pop-up's "All sensors" sheet is open.
    pub sensors_open: bool,
    /// The AI cards' chart: 0 = day (hour by hour), 1 = week, 2 = month (day by day).
    pub chart: u8,
    /// "Brain time" for the animated CPU icon (runs faster when the CPU is busy);
    /// None = draw it still.
    pub anim: Option<f32>,
    /// Where the bar drew the CPU brain, so its frames can redraw just that spot.
    pub brain: std::cell::Cell<Option<Brain>>,
}

/// The CPU brain's place on the bar and how it looks.
#[derive(Clone, Copy)]
pub struct Brain {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub color: Color,
    pub label: Color,
}

/// One animation frame of the CPU brain at its place on the bar.
pub fn brain_frame(p: &mut Painter, b: &Brain, style: &str, dark: bool, level: f32, t: f32) {
    let style = if style == "flat" { "flat" } else { "3d" };
    let live = Live { level: Some(level), phase: Some(t), ..Default::default() };
    icon3d(p, &Look { style, dark, label: b.label }, "cpu", b.x, b.y, b.size, b.color, live);
}

impl Ctx<'_> {
    fn value_color(&self) -> Color {
        parse_color(&self.cfg.colors.value).unwrap_or(if self.dark { rgba(255, 255, 255, 1.0) } else { rgba(20, 20, 20, 1.0) })
    }
    fn label_color(&self) -> Color {
        parse_color(&self.cfg.colors.label).unwrap_or(if self.dark { rgba(255, 255, 255, 0.62) } else { rgba(0, 0, 0, 0.6) })
    }
    fn warn(&self) -> Color {
        parse_color(&self.cfg.colors.warn).unwrap_or(rgba(255, 200, 61, 1.0))
    }
    fn crit(&self) -> Color {
        parse_color(&self.cfg.colors.crit).unwrap_or(rgba(255, 107, 107, 1.0))
    }
}

// =================================================================== bar

struct Cell<'a> {
    item: &'a Item,
    value: String,
    /// Widest expected value, so the bar doesn't jiggle as numbers change.
    template: &'static str,
    num: Option<f64>,
    frac: Option<f32>,
    hist: Option<(&'a Ring, f32)>,
    /// Drawn after the previous item on the same line, behind a slash, without an icon.
    joined: bool,
    /// Part of a joined line ("79°C / 69°C"): the short default names are left out.
    in_join: bool,
}

fn cell<'a>(c: &Ctx<'a>, it: &'a Item) -> Cell<'a> {
    let s = c.snap;
    let h = c.hist;
    let u = c.usage;
    let pct = |v: f64| format!("{:.0}%", v);
    let mut cell = Cell { item: it, value: String::new(), template: "", num: None, frac: None, hist: None, joined: false, in_join: false };
    let mut set = |v: String, t: &'static str, num: Option<f64>, frac: Option<f32>, hist: Option<(&'a Ring, f32)>| {
        cell.value = v;
        cell.template = t;
        cell.num = num;
        cell.frac = frac;
        cell.hist = hist;
    };
    match it.kind.as_str() {
        "cpu" => set(pct(s.cpu), "88%", Some(s.cpu), Some(s.cpu as f32 / 100.0), Some((&h.cpu, 100.0))),
        "cpu_freq" => set(format!("{:.2}GHz", s.cpu_ghz), "9.99GHz", None, None, None),
        "cpu_temp" => match s.cpu_temp {
            Some(t) => set(format!("{:.0}°C", t), "100°C", Some(t), Some(t as f32 / 100.0), None),
            None => set("--".into(), "100°C", None, None, None),
        },
        "board_temp" => match s.board_temp {
            Some(t) => set(format!("{:.0}°C", t), "100°C", Some(t), Some(t as f32 / 100.0), None),
            None => set("--".into(), "100°C", None, None, None),
        },
        "cpu_power" => match s.cpu_watts {
            Some(w) => set(format!("{:.1} W", w), "88.8 W", None, None, None),
            None => set("--".into(), "88.8 W", None, None, None),
        },
        "gpu" => match s.gpu {
            Some(g) => set(pct(g), "88%", Some(g), Some(g as f32 / 100.0), Some((&h.gpu, 100.0))),
            None => set("--".into(), "88%", None, None, None),
        },
        "gpu_temp" => match s.gpu_temp {
            Some(t) => set(format!("{:.0}°C", t), "100°C", Some(t), Some(t as f32 / 100.0), None),
            None => set("--".into(), "100°C", None, None, None),
        },
        "ram" => set(pct(s.ram_pct), "88%", Some(s.ram_pct), Some(s.ram_pct as f32 / 100.0), Some((&h.ram, 100.0))),
        "ram_used" => set(format!("{:.1}G", s.ram_used_gb), "99.9G", Some(s.ram_pct), Some(s.ram_pct as f32 / 100.0), Some((&h.ram, 100.0))),
        "disk" => set(pct(s.disk_busy), "88%", Some(s.disk_busy), Some(s.disk_busy as f32 / 100.0), Some((&h.disk, 100.0))),
        "net_down" => set(format!("{} MB/s", mb(s.net_down)), "9.9 MB/s", None, None, Some((&h.down, h.down.max().max(1024.0)))),
        "net_up" => set(format!("{} MB/s", mb(s.net_up)), "9.9 MB/s", None, None, Some((&h.up, h.up.max().max(1024.0)))),
        "net" => set(
            format!("↓{} ↑{} MB/s", mb(s.net_down), mb(s.net_up)),
            "↓9.9 ↑9.9 MB/s",
            None,
            None,
            Some((&h.down, h.down.max().max(1024.0))),
        ),
        "battery" => match s.battery {
            Some((p, ch)) => set(format!("{:.0}%{}", p, if ch { "⚡" } else { "" }), "100%⚡", Some(100.0 - p), Some(p as f32 / 100.0), None),
            None => set("--".into(), "88%", None, None, None),
        },
        // battery power: "+15.0 W" while charging, "8.2 W" while draining
        "power_draw" => match s.bat_watts {
            Some(w) if w > 0.05 => set(format!("+{:.1} W", w), "+88.8 W", None, None, None),
            Some(w) => set(format!("{:.1} W", -w), "+88.8 W", Some(-w), None, None),
            None => set("--".into(), "+88.8 W", None, None, None),
        },
        "claude_5h_cost" => set(
            if u.claude.block_end.is_some() { fmt_money(u.claude.block_cost) } else { "idle".into() },
            "$999.9",
            None,
            claude_frac(c),
            None,
        ),
        "claude_5h_tokens" => set(
            if u.claude.block_end.is_some() { fmt_tokens(u.claude.block_tokens) } else { "idle".into() },
            "999.9M",
            None,
            claude_frac(c),
            None,
        ),
        "claude_5h_reset" => set(
            u.claude.block_end.map_or("idle".into(), |e| fmt_dur(e - c.now)),
            "4h 59m",
            None,
            claude_frac(c),
            None,
        ),
        "claude_5h_pct" => {
            let p = c.cfg.claude.budget_5h_usd.filter(|b| *b > 0.0).map(|b| u.claude.block_cost / b * 100.0);
            match p {
                Some(p) => set(pct(p), "88%", Some(p), Some(p as f32 / 100.0), None),
                None => set("set budget".into(), "88%", None, None, None),
            }
        }
        "claude_today_cost" => set(fmt_money(u.claude.today_cost), "$999.9", None, None, None),
        "claude_today_tokens" => set(fmt_tokens(u.claude.today_tokens), "999.9M", None, None, None),
        "claude_week_cost" => set(fmt_money(u.claude.week_cost), "$9999", None, None, None),
        "codex_5h" | "codex_week" => {
            let l = if it.kind == "codex_5h" { &u.codex.primary } else { &u.codex.secondary };
            match l {
                Some(l) if l.pct.is_finite() => set(pct(l.pct), "88%", Some(l.pct), Some(l.pct as f32 / 100.0), None),
                Some(_) => set("--%".into(), "88%", None, None, None),
                None => set("--".into(), "88%", None, None, None),
            }
        }
        "codex_5h_reset" => set(
            u.codex.primary.as_ref().filter(|l| l.resets_at > c.now).map_or("--".into(), |l| fmt_dur(l.resets_at - c.now)),
            "4h 59m",
            None,
            None,
            None,
        ),
        "claude_limits" | "codex_limits" => {
            let (a, b) = if it.kind == "claude_limits" {
                (&u.claude.limit_5h, &u.claude.limit_7d)
            } else {
                (&u.codex.primary, &u.codex.secondary)
            };
            let worst = [a, b].iter().filter_map(|l| l.as_ref().map(|l| l.pct)).filter(|v| v.is_finite()).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
            // the 7-day limit can be hidden ("5h 51%" alone)
            let worst = if it.hide_week { limit_pct(a, c.now) } else { worst };
            if it.style == "full" && it.hide_week {
                set(limit_text(a, 300, c.now), "", worst, None, None)
            } else if it.hide_week {
                set(limit_short(a, 300, c.now), "", worst, None, None)
            } else if it.style == "full" {
                set(
                    format!("{} · {}", limit_text(a, 300, c.now), limit_text(b, 10080, c.now)),
                    "", // changes once a minute at most: use the real width, so gaps stay even
                    worst,
                    None,
                    None,
                )
            } else {
                // short: "5h 51% · 7d 42%" (the "bar" style draws its own mini bars)
                set(format!("{} · {}", limit_short(a, 300, c.now), limit_short(b, 10080, c.now)), "", worst, None, None)
            }
        }
        "claude_5h" | "claude_7d" => {
            let l = if it.kind == "claude_5h" { &u.claude.limit_5h } else { &u.claude.limit_7d };
            match l {
                Some(l) if l.pct.is_finite() => set(pct(l.pct), "88%", Some(l.pct), Some(l.pct as f32 / 100.0), None),
                Some(_) => set("--%".into(), "88%", None, None, None),
                None => set("--".into(), "88%", None, None, None),
            }
        }
        "power" => set(
            s.power.map_or("--".into(), |i| crate::power::MODES[i].0.to_string()),
            "", // only changes when you switch modes: no reserved space
            None,
            None,
            None,
        ),
        "clock" => set(clock(it.text.as_deref().unwrap_or("%H:%M")), "00:00", None, None, None),
        "text" => set(it.text.clone().unwrap_or_default(), "", None, None, None),
        _ => {}
    }
    cell
}

/// A thermometer about `s` tall at x (left edge), filled to `frac`. Width ≈ 0.62·s.
fn thermometer(p: &mut Painter, x: f32, cy: f32, s: f32, frac: f32, fill: Color, outline: Color) {
    let cx = x + s * 0.31;
    let tw = (s * 0.26).max(4.0); // tube width
    let br = (s * 0.21).max(3.5); // bulb radius
    let top = cy - s * 0.48;
    let bulb_cy = cy + s * 0.5 - br;
    // outline: tube and bulb
    p.stroke(rect(cx - tw / 2.0, top, cx + tw / 2.0, bulb_cy), tw / 2.0, outline, 1.2);
    p.fill(rect(cx - br, bulb_cy - br, cx + br, bulb_cy + br), br, outline);
    p.fill(rect(cx - br + 1.3, bulb_cy - br + 1.3, cx + br - 1.3, bulb_cy + br - 1.3), br - 1.3, fill);
    // the level inside the tube
    let inner_top = top + 2.0;
    let inner_bot = bulb_cy;
    let level = inner_bot - (inner_bot - inner_top) * frac;
    let w = (tw - 3.2).max(1.5);
    p.fill(rect(cx - w / 2.0, level, cx + w / 2.0, inner_bot + 1.0), w / 2.0, fill);
}

fn claude_frac(c: &Ctx) -> Option<f32> {
    let u = &c.usage.claude;
    if let Some(b) = c.cfg.claude.budget_5h_usd.filter(|b| *b > 0.0) {
        return Some((u.block_cost / b) as f32);
    }
    // otherwise: how much of the 5-hour window has elapsed
    u.block_end.map(|e| 1.0 - (e - c.now) as f32 / (5.0 * 3600.0))
}

/// The two limits behind a claude_limits / codex_limits item.
fn limits_of<'a>(c: &'a Ctx, kind: &str) -> (&'a Option<Limit>, &'a Option<Limit>) {
    let u = c.usage;
    if kind == "claude_limits" { (&u.claude.limit_5h, &u.claude.limit_7d) } else { (&u.codex.primary, &u.codex.secondary) }
}

/// Percentage used now (0 after the window has reset), None when unknown.
fn limit_pct(l: &Option<Limit>, now: i64) -> Option<f64> {
    let l = l.as_ref()?;
    if l.resets_at > 0 && l.resets_at <= now {
        return Some(0.0);
    }
    l.pct.is_finite().then_some(l.pct)
}

/// "5h 51%".
fn limit_short(l: &Option<Limit>, default_min: i64, now: i64) -> String {
    let win = l.as_ref().map(|l| l.window_min).filter(|m| *m > 0).unwrap_or(default_min);
    match limit_pct(l, now) {
        Some(p) => format!("{} {:.0}%", window_short(win), p),
        None => format!("{} --%", window_short(win)),
    }
}

/// "5h 20% used (4h 18m)". After a window resets: 0% and the full window length.
pub fn limit_text(l: &Option<Limit>, default_min: i64, now: i64) -> String {
    let Some(l) = l else {
        return format!("{} --", window_short(default_min));
    };
    let win = if l.window_min > 0 { l.window_min } else { default_min };
    let (pct, left) = if l.resets_at > now { (l.pct, l.resets_at - now) } else { (0.0, win * 60) };
    let pct = if pct.is_finite() { format!("{pct:.0}") } else { "--".into() };
    format!("{} {}% used ({})", window_short(win), pct, fmt_dur(left))
}

/// "Live · checked 20s ago", or why the live check failed and what is shown instead.
fn source_line(now: i64, live_at: i64, note: &str, fallback: &str) -> String {
    if !note.is_empty() {
        if live_at > 0 {
            format!("Live check failed ({note}) · last good {} ago", fmt_dur((now - live_at).max(60)))
        } else {
            format!("Not live ({note}) · {fallback}")
        }
    } else if live_at > 0 {
        let age = (now - live_at).max(0);
        if age < 60 { format!("Live · checked {age}s ago") } else { format!("Live · checked {} ago", fmt_dur(age)) }
    } else {
        format!("Not live · {fallback}")
    }
}

/// 300 -> "5h", 10080 -> "7d"
fn window_short(min: i64) -> String {
    if min >= 1440 && min % 1440 == 0 {
        format!("{}d", min / 1440)
    } else if min % 60 == 0 {
        format!("{}h", min / 60)
    } else {
        format!("{min}m")
    }
}

/// Bytes per second as megabytes per second (1 MB = 1,000,000 bytes), always in MB.
fn mb(bps: f64) -> String {
    let v = bps / 1e6;
    if v >= 100.0 { format!("{:.0}", v) } else { format!("{:.1}", v) }
}

fn clock(fmt: &str) -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let mut out = String::new();
    let mut it = fmt.chars();
    while let Some(ch) = it.next() {
        if ch != '%' {
            out.push(ch);
            continue;
        }
        match it.next() {
            Some('H') => out += &format!("{:02}", t.wHour),
            Some('I') => out += &format!("{}", (t.wHour + 11) % 12 + 1),
            Some('M') => out += &format!("{:02}", t.wMinute),
            Some('S') => out += &format!("{:02}", t.wSecond),
            Some('p') => out += if t.wHour < 12 { "AM" } else { "PM" },
            Some('d') => out += &format!("{:02}", t.wDay),
            Some('m') => out += &format!("{:02}", t.wMonth),
            Some('a') => out += ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][t.wDayOfWeek as usize % 7],
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

fn level_color(c: &Ctx, it: &Item, num: Option<f64>) -> Color {
    // built-in steps where the settings file sets none: battery drain over 20 W is fast, over 35 W very fast
    let (warn, crit) = match it.kind.as_str() {
        "power_draw" => (it.warn.or(Some(20.0)), it.crit.or(Some(35.0))),
        _ => (it.warn, it.crit),
    };
    match num {
        Some(v) if crit.is_some_and(|x| v >= x) => c.crit(),
        Some(v) if warn.is_some_and(|x| v >= x) => c.warn(),
        _ => c.value_color(),
    }
}

fn on_side(it: &Item, side: usize) -> bool {
    (it.side.as_deref() == Some("right")) == (side == 1)
}

/// Items with nothing to show on this PC stay off the bar: no battery on a desktop,
/// no board sensor without the helper, Claude Code / Codex not installed.
fn available(c: &Ctx, it: &Item) -> bool {
    match it.kind.as_str() {
        "board_temp" => c.snap.board_temp.is_some(),
        "battery" | "power_draw" => c.snap.battery.is_some(),
        k if k.starts_with("claude_") => c.usage.claude.found,
        k if k.starts_with("codex_") => c.usage.codex.found,
        _ => true,
    }
}

fn on_bar(c: &Ctx, it: &Item, side: usize) -> bool {
    on_side(it, side) && available(c, it)
}

/// Does this bar (0 = left, 1 = right) have anything to show?
pub fn has_items(c: &Ctx, side: usize) -> bool {
    (side == 0 && c.error.is_some()) || c.cfg.items.iter().any(|it| on_bar(c, it, side))
}

/// A key of everything visible on the bar; when it is unchanged we skip the redraw.
pub fn bar_key(c: &Ctx, side: usize) -> String {
    let mut k = String::with_capacity(128);
    for it in c.cfg.items.iter().filter(|it| on_bar(c, it, side)) {
        let cl = cell(c, it);
        k += &cl.value;
        k.push('|');
        if matches!(it.style.as_str(), "graph") {
            if let Some((r, _)) = cl.hist {
                k += &format!("{:?}", r.buf.back());
            }
        }
        if matches!(it.style.as_str(), "bar" | "ring") {
            k += &format!("{:.3}", cl.frac.unwrap_or(0.0));
        }
    }
    k.push(if c.dark { 'd' } else { 'l' });
    if let Some(e) = c.error.filter(|_| side == 0) {
        k += e;
    }
    k
}

/// Measure (draw = false) or draw one bar. Returns the width in DIPs.
/// Items with `below: true` stack under the previous item (two lines in one column).
pub fn bar(p: &mut Painter, c: &Ctx, height: f32, draw: bool, side: usize) -> f32 {
    let b = &c.cfg.bar;
    let mut cells: Vec<Cell> = c.cfg.items.iter().filter(|it| on_bar(c, it, side)).map(|it| cell(c, it)).collect();
    if let Some(e) = c.error.filter(|_| side == 0) {
        // show config errors right on the bar, so a typo is obvious
        let value = format!("settings error: {}", e.chars().take(48).collect::<String>());
        cells.insert(0, Cell { item: &ERR_ITEM, value, template: "", num: None, frac: None, hist: None, joined: false, in_join: false });
    }
    // columns of lines; a line holds one item plus any items joined to it
    let mut groups: Vec<Vec<Vec<Cell>>> = Vec::new();
    for mut cl in cells {
        let after_item = groups.last().is_some_and(|g| g[0][0].item.kind != "sep") && cl.item.kind != "sep";
        if cl.item.join && after_item {
            cl.joined = true;
            cl.in_join = true;
            let line = groups.last_mut().unwrap().last_mut().unwrap();
            line[0].in_join = true;
            line.push(cl);
        } else if cl.item.below && after_item {
            groups.last_mut().unwrap().push(vec![cl]);
        } else {
            groups.push(vec![vec![cl]]);
        }
    }
    let mut x = b.padding_x;
    let n = groups.len();
    for (gi, g) in groups.iter().enumerate() {
        let lines = g.len();
        let k = if lines > 1 { b.stack_scale } else { 1.0 };
        let line_h = b.font_size * k * 1.32;
        let mut w: f32 = 0.0;
        for (li, line) in g.iter().enumerate() {
            let cy = height / 2.0 + (li as f32 - (lines - 1) as f32 / 2.0) * line_h;
            let band = if lines > 1 { (cy - line_h / 2.0, cy + line_h / 2.0) } else { (0.0, height) };
            let mut lx = x;
            for (ji, cl) in line.iter().enumerate() {
                if ji > 0 {
                    // "/" between joined items
                    let f = Font { family: &b.font, size: b.font_size * k, weight: b.font_weight };
                    lx += b.label_spacing;
                    let sw = if draw { p.text("/", &f, lx, cy, with_alpha(c.label_color(), 0.7)) } else { p.measure("/", &f).0 };
                    lx += sw + b.label_spacing;
                }
                lx += draw_cell(p, c, cl, lx, cy, k, band, height, draw);
            }
            w = w.max(lx - x);
        }
        x += w;
        if gi + 1 < n {
            x += b.item_spacing;
        }
    }
    x + b.padding_x
}

/// Power mode gauge: low / medium / high needle (Segoe Fluent "Speed Off / Medium / High").
pub const POWER_ICONS: [&str; 3] = ["\u{EC48}", "\u{EC49}", "\u{EC4A}"];
/// Efficiency = green, Balanced = blue, Performance = orange.
const POWER_COLORS: [(u8, u8, u8); 3] = [(108, 203, 95), (76, 194, 255), (255, 140, 66)];

pub fn power_color(i: usize) -> Color {
    let (r, g, b) = POWER_COLORS[i.min(2)];
    rgba(r, g, b, 1.0)
}

/// Battery glyph for a charge level, with a bolt while charging.
pub fn battery_glyph(pct: f64, charging: bool) -> String {
    let i = (pct / 10.0).round().clamp(0.0, 10.0) as u32;
    let code = if charging {
        match i {
            9 => 0xE83E,
            10 => 0xEA93,
            i => 0xE85A + i,
        }
    } else {
        match i {
            10 => 0xE83F,
            i => 0xE850 + i,
        }
    };
    char::from_u32(code).map(String::from).unwrap_or_default()
}

fn is_battery_glyph(s: &str) -> bool {
    let mut it = s.chars();
    match (it.next(), it.next()) {
        (Some(ch), None) => matches!(ch as u32, 0xE850..=0xE862 | 0xE83E | 0xE83F | 0xEA93),
        _ => false,
    }
}

/// An icon that follows the live state, when the item uses one of the stock icons.
fn live_icon(c: &Ctx, it: &Item) -> Option<String> {
    let icon = it.icon.as_deref()?;
    match it.kind.as_str() {
        "power" if POWER_ICONS.contains(&icon) => c.snap.power.map(|i| POWER_ICONS[i.min(2)].to_string()),
        "battery" if is_battery_glyph(icon) => c.snap.battery.map(|(p, ch)| battery_glyph(p, ch)),
        _ => None,
    }
}

/// The power item takes the colour of the mode, unless you picked your own colour.
fn live_color(c: &Ctx, it: &Item) -> Option<Color> {
    if it.kind == "power" && it.color.as_deref().is_none_or(|s| s.eq_ignore_ascii_case("#FFB547")) {
        c.snap.power.map(power_color)
    } else {
        None
    }
}

// ------------------------------------------------------------------ 3D icons

/// Live state shown inside an icon: CPU load, temperature level, battery charge.
#[derive(Default, Clone, Copy)]
struct Live {
    level: Option<f32>,
    charging: bool,
    /// Colour of the live part (hot = amber / red); None = the icon colour.
    fill: Option<Color>,
    /// Small badge on a thermometer saying what it measures: "cpu" or "board".
    badge: Option<&'static str>,
    /// Animation time (the CPU brain), None = still.
    phase: Option<f32>,
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}

/// "3d" (default), "flat" or "classic" (the font glyphs).
fn icon_style(c: &Ctx) -> &'static str {
    match c.cfg.bar.icon_style.as_str() {
        "flat" => "flat",
        "classic" => "classic",
        _ => "3d",
    }
}

/// The 3D icon to draw for a bar item, or None to keep its glyph / logo / label.
fn icon3d_for(c: &Ctx, it: &Item, icon: &str) -> Option<&'static str> {
    if icon_style(c) == "classic" || (icon.starts_with("logo:") && icon != "logo:ram") {
        return None;
    }
    crate::icons::for_kind(&it.kind)
}

/// The old font glyph for a 3D icon name (icon style "classic").
fn classic_glyph(name: &str) -> &'static str {
    match name {
        "cpu" => "\u{E950}",
        "bolt" => "\u{E945}",
        "thermo" => "\u{E9CA}",
        "ram" => "logo:ram",
        "gpu" => "\u{E7F4}",
        "folder" => "\u{EC50}",
        "net" => "\u{E8CB}",
        "battery" => "\u{E83F}",
        _ => "",
    }
}

/// What an icon needs to know about where it is drawn.
pub struct Look<'a> {
    pub style: &'a str,
    pub dark: bool,
    /// Colour of labels (used for metal parts in the flat style).
    pub label: Color,
}

fn look<'a>(c: &'a Ctx) -> Look<'a> {
    Look { style: icon_style(c), dark: c.dark, label: c.label_color() }
}

/// An item's icon as the bar would draw it, for the settings list (with a sample level).
/// Returns false when the item has no 3D icon (or the style is "classic").
#[allow(clippy::too_many_arguments)]
pub fn icon_preview(p: &mut Painter, kind: &str, icon: &str, style: &str, dark: bool, x: f32, y: f32, size: f32, color: Color, on: bool) -> bool {
    let style = match style {
        "flat" => "flat",
        "classic" => return false,
        _ => "3d",
    };
    if icon.is_empty() || (icon.starts_with("logo:") && icon != "logo:ram") {
        return false;
    }
    let Some(name) = crate::icons::for_kind(kind) else { return false };
    let label = if dark { rgba(220, 224, 230, 1.0) } else { rgba(60, 64, 72, 1.0) };
    let live = match name {
        "cpu" => Live { level: Some(0.45), ..Default::default() },
        "thermo" => Live {
            level: Some(0.55),
            badge: match kind {
                "cpu_temp" => Some("cpu"),
                "board_temp" => Some("board"),
                _ => None,
            },
            ..Default::default()
        },
        "battery" => Live { level: Some(0.8), fill: Some(rgba(108, 203, 95, 1.0)), ..Default::default() },
        _ => Live::default(),
    };
    let color = if on { color } else { with_alpha(color, 0.45) };
    let w = size * crate::icons::width(name) / 24.0;
    // wide icons are drawn a little smaller so they fit the same column
    let s = if w > size { size * 0.8 } else { size };
    icon3d(p, &Look { style, dark, label }, name, x, y + (size - s) / 2.0, s, color, live);
    true
}

/// A colour icon in a size x size box at (x, y): depth below, gradient body, a soft
/// shine on top, coloured details, then the live part (load, level, charge).
#[allow(clippy::too_many_arguments)]
fn icon3d(p: &mut Painter, lk: &Look, name: &str, x: f32, y: f32, size: f32, base: Color, live: Live) -> f32 {
    use crate::icons::Tone::*;
    let flat = lk.style == "flat";
    let white = rgba(255, 255, 255, 1.0);
    let black = rgba(0, 0, 0, 1.0);
    let alt = rgba(255, 143, 177, 1.0);
    let k = size / 24.0;
    // a thermometer with a badge moves left to make room for it
    let x0 = x;
    let x = if name == "thermo" && live.badge.is_some() { x - 3.5 * k } else { x };
    let tone = |t: crate::icons::Tone, base: Color| -> (Color, Color) {
        if flat {
            let f = match t {
                Body => base,
                Dark => mix(base, black, 0.32),
                Deep => mix(base, black, 0.58),
                Light => mix(base, white, 0.6),
                Gold => rgba(232, 190, 92, 1.0),
                Metal => with_alpha(lk.label, 0.9),
                Alt => alt,
                Paper => rgba(248, 249, 251, 1.0),
                Ink => rgba(120, 128, 140, 1.0),
            };
            return (f, f);
        }
        match t {
            Body => (mix(base, white, 0.42), mix(base, black, 0.2)),
            Dark => (mix(base, black, 0.1), mix(base, black, 0.42)),
            Deep => (mix(base, black, 0.66), mix(base, black, 0.48)),
            Light => (mix(base, white, 0.8), mix(base, white, 0.45)),
            Gold => (rgba(255, 228, 146, 1.0), rgba(205, 150, 44, 1.0)),
            Metal => {
                if lk.dark {
                    (rgba(248, 250, 252, 1.0), rgba(150, 160, 174, 1.0))
                } else {
                    (rgba(255, 255, 255, 1.0), rgba(168, 176, 188, 1.0))
                }
            }
            Alt => (mix(alt, white, 0.38), mix(alt, black, 0.2)),
            Paper => (rgba(255, 255, 255, 1.0), rgba(222, 227, 234, 1.0)),
            Ink => (rgba(98, 106, 118, 1.0), rgba(120, 128, 140, 1.0)),
        }
    };
    let g = (2.0, 22.0);
    // a thin rim keeps light shapes visible on a light taskbar
    let rim = |t: crate::icons::Tone| (!lk.dark && matches!(t, Metal)).then_some((rgba(0, 0, 0, 0.35), 0.9));
    let layers = crate::icons::layers(name);
    if !flat {
        // depth: a darker copy of the outer parts, just below
        for ly in layers.iter().filter(|l| matches!(l.tone, Body | Dark | Metal | Alt | Gold)) {
            let (_, b) = tone(ly.tone, base);
            let d = with_alpha(mix(b, black, 0.5), 0.85);
            p.shape(ly.d, x, y, size, 1.3, d, d, g, None);
        }
    }
    for ly in layers {
        let (a, b) = tone(ly.tone, base);
        p.shape(ly.d, x, y, size, 0.0, a, b, g, rim(ly.tone));
        if !flat && matches!(ly.tone, Body | Alt) {
            // shine: white fading out towards the middle
            p.shape(ly.d, x, y, size, 0.0, rgba(255, 255, 255, 0.42), rgba(255, 255, 255, 0.0), (2.0, 13.0), None);
        }
    }
    let at = |r: (f32, f32, f32, f32)| (x + r.0 * k, y + r.1 * k, x + r.2 * k, y + r.3 * k);
    let fill = live.fill.unwrap_or(base);
    let grad = |col: Color| if flat { (col, col) } else { (mix(col, white, 0.45), mix(col, black, 0.15)) };
    match name {
        "cpu" => {
            // the brain's grooves, in a darker tone of its colour
            p.lines(crate::icons::BRAIN_GROOVES, x, y, size, mix(base, black, 0.55), 1.6);
            p.lines(crate::icons::BRAIN_CER, x, y, size, mix(base, black, 0.62), 1.0);
            if let Some(t) = live.phase {
                // signals run along the grooves: one when idle, four when busy
                let f = live.level.unwrap_or(0.0).clamp(0.0, 1.0);
                let n = 1 + (f * 3.0).round() as usize;
                for (i, d) in crate::icons::BRAIN_PATHS.iter().take(n).enumerate() {
                    let s = (t * 0.7 + i as f32 * 0.37).fract();
                    if let Some((px, py)) = p.point_on(d, s) {
                        let al = (s * std::f32::consts::PI).sin();
                        let (cx, cy) = (x + px * k, y + py * k);
                        let (r1, r0) = (2.6 * k, 1.25 * k);
                        p.fill(rect(cx - r1, cy - r1, cx + r1, cy + r1), r1, rgba(255, 255, 255, 0.4 * al));
                        p.fill(rect(cx - r0, cy - r0, cx + r0, cy + r0), r0, rgba(255, 255, 255, al));
                    }
                }
            }
        }
        "thermo" => {
            let (l, t, r, b) = at(crate::icons::THERMO_TUBE);
            p.fill(rect(l, t, r, b), (r - l) / 2.0, rgba(0, 0, 0, if lk.dark { 0.42 } else { 0.22 }));
            let f = live.level.unwrap_or(0.5).clamp(0.0, 1.0);
            let top = b - (b - t - (r - l) * 0.3) * f;
            let (a, bb) = grad(fill);
            p.fill_grad(rect(l + 0.4 * k, top, r - 0.4 * k, b + 1.0 * k), (r - l) / 2.0, a, bb);
            for ly in crate::icons::THERMO_BULB {
                let (a, bb) = tone(Body, fill);
                p.shape(ly.d, x, y, size, 0.0, a, bb, (14.0, 21.0), None);
            }
            if !flat {
                p.fill(rect(x + 10.0 * k, y + 15.3 * k, x + 11.8 * k, y + 17.1 * k), 0.9 * k, rgba(255, 255, 255, 0.7));
            }
            if let Some(b) = live.badge {
                badge(p, lk, b, x0, y, k, flat);
            }
        }
        "battery" => {
            let (l, t, r, b) = at(crate::icons::BATTERY_IN);
            p.fill(rect(l, t, r, b), 1.0 * k, rgba(0, 0, 0, if lk.dark { 0.42 } else { 0.18 }));
            let f = live.level.unwrap_or(1.0).clamp(0.0, 1.0);
            if f > 0.01 {
                let (a, bb) = grad(fill);
                p.fill_grad(rect(l, t, l + (r - l) * f, b), 1.0 * k, a, bb);
            }
            if live.charging {
                p.shape(crate::icons::BATTERY_BOLT, x, y, size, 0.0, white, rgba(255, 244, 214, 1.0), g, Some((rgba(0, 0, 0, 0.55), 1.1)));
            }
        }
        _ => {}
    }
    size * crate::icons::width(name) / 24.0
}

/// The small badge in the lower right of a thermometer: a processor chip ("cpu")
/// or a green circuit board ("board"), so the two temperatures can't be mixed up.
fn badge(p: &mut Painter, lk: &Look, which: &str, x: f32, y: f32, k: f32, flat: bool) {
    let white = rgba(255, 255, 255, 1.0);
    let black = rgba(0, 0, 0, 1.0);
    let at = |l: f32, t: f32, r: f32, b: f32| rect(x + l * k, y + t * k, x + r * k, y + b * k);
    let g = |col: Color| if flat { (col, col) } else { (mix(col, white, 0.4), mix(col, black, 0.2)) };
    let gold = if flat { (rgba(232, 190, 92, 1.0), rgba(232, 190, 92, 1.0)) } else { (rgba(255, 228, 146, 1.0), rgba(205, 150, 44, 1.0)) };
    // a dark ring keeps the badge apart from the thermometer behind it
    p.fill(at(13.2, 12.6, 23.8, 23.2), 2.4 * k, rgba(0, 0, 0, if lk.dark { 0.55 } else { 0.3 }));
    if which == "cpu" {
        // a small pink brain, like the CPU icon
        let pink = rgba(255, 143, 177, 1.0);
        let (a, b) = g(pink);
        let bs = 10.4 * k;
        let (bx, by) = (x + 13.3 * k, y + 12.7 * k);
        for ly in crate::icons::BRAIN_TOP {
            p.shape(ly.d, bx, by, bs, 0.0, a, b, (2.0, 22.0), None);
        }
        p.fill(rect(bx + bs * 0.475, by + bs * 0.17, bx + bs * 0.525, by + bs * 0.8), 0.0, mix(pink, black, 0.5));
    } else {
        let (a, b) = g(rgba(76, 175, 110, 1.0));
        p.fill_grad(at(14.4, 14.0, 22.6, 21.8), 1.2 * k, a, b);
        // gold tracks and a tiny chip
        p.fill_grad(at(15.6, 15.6, 21.4, 16.6), 0.0, gold.0, gold.1);
        p.fill_grad(at(15.6, 15.6, 16.6, 20.4), 0.0, gold.0, gold.1);
        p.fill(at(18.0, 17.8, 21.4, 20.6), 0.4 * k, rgba(30, 36, 44, 1.0));
    }
}

/// Battery charge colour: green, then amber at 20%, red at 10%.
fn battery_fill(c: &Ctx, pct: f64) -> Color {
    if pct <= 10.0 {
        c.crit()
    } else if pct <= 20.0 {
        c.warn()
    } else {
        rgba(108, 203, 95, 1.0)
    }
}

/// The live part of a battery icon.
fn battery_live(c: &Ctx) -> Live {
    match c.snap.battery {
        Some((pct, ch)) => Live {
            level: Some(pct as f32 / 100.0),
            charging: ch && c.snap.bat_watts.is_none_or(|w| w > 0.05),
            fill: Some(battery_fill(c, pct)),
            badge: None,
            phase: None,
        },
        None => Live::default(),
    }
}

/// Thermometer level: 30 °C empty, 100 °C full.
fn temp_frac(t: f64) -> f32 {
    ((t - 30.0) / 70.0).clamp(0.0, 1.0) as f32
}

/// One item at (x, cy). `k` scales text (stacked items are smaller). Returns its width.
fn draw_cell(p: &mut Painter, c: &Ctx, cl: &Cell, x0: f32, cy: f32, k: f32, band: (f32, f32), height: f32, draw: bool) -> f32 {
    let b = &c.cfg.bar;
    let it = cl.item;
    let font = Font { family: &b.font, size: b.font_size * k, weight: b.font_weight };
    let icon_font = Font { family: &b.icon_font, size: b.icon_size * k, weight: 400 };
    let small = Font { family: &b.font, size: b.font_size * 0.85 * k, weight: b.font_weight };
    let accent = live_color(c, it).or_else(|| it.color.as_deref().and_then(parse_color)).unwrap_or(c.value_color());
    // some icons follow the live state (power mode gauge, battery level)
    let icon_now = live_icon(c, it).or_else(|| it.icon.clone()).filter(|s| !s.is_empty() && !cl.joined);
    let mut x = x0;
    if it.kind == "sep" {
        if draw {
            p.line(x + 0.5, height * 0.3, x + 0.5, height * 0.7, with_alpha(c.label_color(), 0.5), 1.0);
        }
        return 1.0;
    }
    let style = it.style.as_str();
    // 1) icon / logo / label / ring
    let limits = matches!(it.kind.as_str(), "claude_limits" | "codex_limits");
    if style == "ring" && !limits {
        let r = (b.font_size * k * 0.62).round();
        if draw {
            p.ring(x + r, cy, r - 1.0, 2.4, cl.frac.unwrap_or(0.0), accent, with_alpha(c.label_color(), 0.25));
        }
        x += r * 2.0 + b.label_spacing;
    } else if let Some(name) = icon_now.as_deref().and_then(|i| icon3d_for(c, it, i)) {
        let size = (b.icon_size * k * 1.15).round();
        if draw {
            let live = match name {
                "cpu" => Live { level: cl.frac, phase: c.anim, ..Default::default() },
                "thermo" => {
                    let hot = level_color(c, it, cl.num);
                    let badge = match it.kind.as_str() {
                        "cpu_temp" => Some("cpu"),
                        "board_temp" => Some("board"),
                        _ => None,
                    };
                    Live { level: Some(temp_frac(cl.num.unwrap_or(0.0))), fill: (hot != c.value_color()).then_some(hot), badge, ..Default::default() }
                }
                "battery" => battery_live(c),
                _ => Live::default(),
            };
            icon3d(p, &look(c), name, x, cy - size / 2.0, size, accent, live);
            if name == "cpu" && c.anim.is_some() {
                c.brain.set(Some(Brain { x, y: cy - size / 2.0, size, color: accent, label: c.label_color() }));
            }
        }
        x += size * crate::icons::width(name) / 24.0 + b.label_spacing;
    } else if let Some(icon) = icon_now.as_deref() {
        if let Some(name) = icon.strip_prefix("logo:") {
            let size = (b.icon_size * k * 1.12).round();
            if draw {
                let col = it.color.as_deref().and_then(parse_color).or_else(|| crate::logo::brand_color(name)).unwrap_or(c.value_color());
                p.logo(name, x, cy - size / 2.0, size, col);
            }
            x += size + b.label_spacing;
        } else if matches!(it.kind.as_str(), "cpu_temp" | "board_temp") {
            // a live thermometer: it fills up as the temperature rises, and turns amber / red when hot
            let s = (b.icon_size * k).round();
            if draw {
                let t = cl.num.unwrap_or(0.0);
                let frac = ((t - 30.0) / 70.0).clamp(0.0, 1.0) as f32; // 30 °C empty, 100 °C full
                let hot = level_color(c, it, cl.num);
                let fill = if hot == c.value_color() { accent } else { hot };
                thermometer(p, x, cy, s, frac, fill, with_alpha(c.label_color(), 0.9));
            }
            x += s * 0.62 + b.label_spacing;
        } else {
            let w = if draw { p.text(icon, &icon_font, x, cy, accent) } else { p.measure(icon, &icon_font).0 };
            // the CPU chip fills up from the bottom with the current load
            if draw && it.kind == "cpu" && icon == "\u{E950}" {
                let s = b.icon_size * k;
                // inside of the chip outline (measured from the glyph; it sits a bit below centre)
                let (l, r) = (x + w * 0.30, x + w * 0.71);
                let (t, bot) = (cy - s * 0.12, cy + s * 0.29);
                let f = cl.frac.unwrap_or(0.0).clamp(0.0, 1.0);
                if f > 0.02 {
                    p.fill(rect(l, bot - (bot - t) * f, r, bot), 0.0, accent);
                }
            }
            x += w + b.label_spacing;
        }
    }
    // a short name before the value, so similar items can't be mixed up ("CPU 54°C", "Board 56°C")
    // (a joined line like "79°C / 69°C" leaves the short names out; your own labels stay)
    let label = it.label.as_deref().filter(|s| !s.is_empty()).or(match it.kind.as_str() {
        _ if cl.in_join => None,
        "cpu_temp" => Some("CPU"),
        "board_temp" => Some("Board"),
        "cpu_power" => Some("CPU"),
        _ => None,
    });
    if let (Some(l), false) = (label, style == "ring") {
        let col = if it.color.is_some() && icon_now.is_none() && !cl.joined { accent } else { c.label_color() };
        let w = if draw { p.text(l, &small, x, cy, col) } else { p.measure(l, &small).0 };
        x += w + b.label_spacing * 0.8;
    }
    // usage limits as two mini bars: "5h ▬▬▭ 51%   7d ▬▭▭ 42%" (fixed width, so nothing shifts)
    if matches!(style, "bar" | "ring") && limits {
        let (la, lb) = limits_of(c, &it.kind);
        let ring = style == "ring";
        let rr = (b.font_size * k * 0.55).round();
        let bar_w = if ring { rr * 2.0 } else { (b.graph_width * k).round() };
        let pct_w = p.measure("88%", &font).0;
        let n = if it.hide_week { 1 } else { 2 };
        for (i, (l, win)) in [(la, 300), (lb, 10080)].into_iter().take(n).enumerate() {
            if i > 0 {
                x += b.label_spacing * 2.0;
            }
            let win = l.as_ref().map(|l| l.window_min).filter(|m| *m > 0).unwrap_or(win);
            let name = window_short(win);
            let nw = if draw { p.text(&name, &small, x, cy, c.label_color()) } else { p.measure(&name, &small).0 };
            x += nw + 4.0;
            let pct = limit_pct(l, c.now);
            let col = level_color(c, it, pct);
            if draw {
                // normal = the brand colour (Claude orange); warn / crit colours when high
                let base = it
                    .color
                    .as_deref()
                    .and_then(parse_color)
                    .or_else(|| icon_now.as_deref().and_then(|i| i.strip_prefix("logo:")).and_then(crate::logo::brand_color))
                    .unwrap_or(accent);
                let fill = if col == c.value_color() { base } else { col };
                let frac = pct.unwrap_or(0.0) as f32 / 100.0;
                if ring {
                    p.ring(x + rr, cy, rr - 1.0, 2.2, frac, fill, with_alpha(c.label_color(), 0.25));
                } else {
                    p.progress(rect(x, cy - 2.0, x + bar_w, cy + 2.0), frac, fill, with_alpha(c.label_color(), 0.22));
                }
            }
            x += bar_w + 5.0;
            let txt = pct.map_or("--%".to_string(), |v| format!("{v:.0}%"));
            if draw {
                p.text(&txt, &font, x, cy, col);
            }
            x += p.measure(&txt, &font).0.max(pct_w);
        }
        if draw {
            let pad = b.item_spacing / 2.0;
            c.hits.borrow_mut().push((it.kind.clone(), [x0 - pad, band.0, x + pad, band.1]));
        }
        return x - x0;
    }
    // 2) value, with a stable minimum width
    let vw = p.measure(&cl.value, &font).0;
    // (a joined line keeps its values tight, so the "/" has the same space on both sides)
    let tw = if cl.template.is_empty() || cl.in_join { 0.0 } else { p.measure(cl.template, &font).0 };
    if draw {
        let col = if it.kind == "text" && it.color.is_some() {
            accent
        } else if std::ptr::eq(it, &ERR_ITEM) {
            c.crit()
        } else {
            level_color(c, it, cl.num)
        };
        p.text(&cl.value, &font, x, cy, col);
    }
    x += vw.max(tw);
    // 3) optional mini graph / bar
    match style {
        "graph" => {
            if let Some((r, max)) = cl.hist {
                x += b.label_spacing;
                if draw {
                    let data: Vec<f32> = r.buf.iter().rev().take(30).rev().copied().collect();
                    let half = ((band.1 - band.0) * 0.26).min(height * 0.26);
                    let gr = rect(x, cy - half, x + b.graph_width, cy + half);
                    p.fill(gr, 3.0, with_alpha(c.label_color(), 0.08));
                    p.graph(gr, &data, max, accent, 1.2);
                }
                x += b.graph_width;
            }
        }
        "bar" => {
            if cl.frac.is_some() {
                x += b.label_spacing;
                if draw {
                    p.progress(rect(x, cy - 2.0, x + b.graph_width, cy + 2.0), cl.frac.unwrap_or(0.0), accent, with_alpha(c.label_color(), 0.2));
                }
                x += b.graph_width;
            }
        }
        _ => {}
    }
    if draw {
        let pad = b.item_spacing / 2.0;
        c.hits.borrow_mut().push((it.kind.clone(), [x0 - pad, band.0, x + pad, band.1]));
    }
    x - x0
}

static ERR_ITEM: Item = Item {
    kind: String::new(),
    style: String::new(),
    icon: None,
    label: None,
    color: None,
    warn: None,
    crit: None,
    text: None,
    side: None,
    below: false,
    join: false,
    hide_week: false,
};

// =================================================================== popup

pub struct Theme {
    pub bg: Color,
    pub border: Color,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub track: Color,
    /// Card background, its edge, and a hovered button.
    pub card: Color,
    pub card_border: Color,
    pub hover: Color,
}

pub fn theme(c: &Ctx) -> Theme {
    let dark = match c.cfg.popup.theme.as_str() {
        "dark" => true,
        "light" => false,
        _ => c.dark,
    };
    let o = c.cfg.popup.opacity.clamp(0.3, 1.0);
    if dark {
        Theme {
            bg: rgba(24, 24, 27, o),
            border: rgba(255, 255, 255, 0.10),
            text: rgba(255, 255, 255, 0.95),
            dim: rgba(255, 255, 255, 0.60),
            faint: rgba(255, 255, 255, 0.07),
            track: rgba(255, 255, 255, 0.10),
            card: rgba(255, 255, 255, 0.045),
            card_border: rgba(255, 255, 255, 0.06),
            hover: rgba(255, 255, 255, 0.12),
        }
    } else {
        Theme {
            bg: rgba(243, 243, 245, o),
            border: rgba(0, 0, 0, 0.10),
            text: rgba(0, 0, 0, 0.90),
            dim: rgba(0, 0, 0, 0.56),
            faint: rgba(0, 0, 0, 0.05),
            track: rgba(0, 0, 0, 0.08),
            card: rgba(255, 255, 255, 0.85),
            card_border: rgba(0, 0, 0, 0.06),
            hover: rgba(0, 0, 0, 0.07),
        }
    }
}

/// Outer margin of the pop-up.
const PAD: f32 = 14.0;
/// Space between cards.
const GAP: f32 = 10.0;
/// Space inside a card.
const CP: f32 = 12.0;
/// Height of one hardware tile.
const TILE_H: f32 = 88.0;
const COL_GAP: f32 = 14.0;
const FOOTER: f32 = 34.0;

/// Hardware sections drawn as small tiles, two per row.
const TILES: &[&str] = &["cpu", "temps", "memory", "gpu", "disk", "network", "battery"];

/// Status line shown while "Free up memory" runs.
pub const FREEING: &str = "Freeing memory…";

fn accent_of(c: &Ctx, kind: &str, fallback: Color) -> Color {
    c.cfg
        .items
        .iter()
        .find(|i| i.kind == kind || i.kind.starts_with(&format!("{kind}_")))
        .and_then(|i| i.color.as_deref())
        .and_then(parse_color)
        .unwrap_or(fallback)
}

fn green() -> Color {
    rgba(108, 203, 95, 1.0)
}

fn hovered(c: &Ctx, id: &str) -> bool {
    c.hover.as_deref() == Some(id)
}

struct Fonts<'a> {
    f: Font<'a>,
    fb: Font<'a>,
    fsm: Font<'a>,
    ic: Font<'a>,
    ic_sm: Font<'a>,
    big: Font<'a>,
    btn: Font<'a>,
}

fn fonts<'a>(c: &Ctx<'a>) -> Fonts<'a> {
    let fs = c.cfg.popup.font_size;
    let fam = c.cfg.bar.font.as_str();
    let icf = c.cfg.bar.icon_font.as_str();
    Fonts {
        f: Font { family: fam, size: fs, weight: 400 },
        fb: Font { family: fam, size: fs, weight: 600 },
        fsm: Font { family: fam, size: fs * 0.88, weight: 400 },
        ic: Font { family: icf, size: fs * 1.05, weight: 400 },
        ic_sm: Font { family: icf, size: fs * 0.9, weight: 400 },
        big: Font { family: fam, size: fs * 1.8, weight: 600 },
        btn: Font { family: fam, size: fs * 0.95, weight: 600 },
    }
}

/// Cards that can be folded to one line (the chevron in their header).
const FOLDABLE: &[&str] = &["claude", "codex", "power", "apps"];
/// Room kept at the right of a card's header for that chevron.
const FOLD_W: f32 = 26.0;

fn is_folded(c: &Ctx, name: &str) -> bool {
    // the Memory card is "apps" inside, "memory" in the settings file
    let key = if name == "apps" { "memory" } else { name };
    FOLDABLE.contains(&name) && c.cfg.popup.folded.iter().any(|f| f == key)
}

/// Is this section worth showing right now?
fn shown(c: &Ctx, name: &str) -> bool {
    match name {
        "gpu" => c.snap.gpu.is_some(),
        "battery" => c.snap.battery.is_some(),
        "temps" => c.snap.cpu_temp.is_some() || c.snap.board_temp.is_some(),
        // only when installed on this PC
        "claude" => c.cfg.claude.enabled && c.usage.claude.found,
        "codex" => c.cfg.codex.enabled && c.usage.codex.found,
        "power" => c.snap.power.is_some(),
        "cpu" | "memory" | "disk" | "network" | "apps" | "sensors" => true,
        _ => false,
    }
}

/// A column is a list of blocks: a full-width card, or a grid of hardware tiles.
enum Block<'a> {
    Card(&'a str),
    Tiles(Vec<&'a str>),
}

fn blocks<'a>(names: &[&'a str]) -> Vec<Block<'a>> {
    let mut out: Vec<Block> = Vec::new();
    for &n in names {
        if TILES.contains(&n) {
            if let Some(Block::Tiles(v)) = out.last_mut() {
                v.push(n);
                continue;
            }
            out.push(Block::Tiles(vec![n]));
        } else {
            out.push(Block::Card(n));
        }
    }
    out
}

/// Height of an AI card's content. It is the same with or without data, so the
/// pop-up does not jump when usage shows up.
const AI_H: f32 = 22.0 + 28.0 + LIMIT_ROW_H * 2.0 + 18.0 + 12.0 + CHART_H;

/// The battery part of the Power mode card, and the "% used" row of the Memory card.
const BATTERY_H: f32 = 98.0;
const RAM_USE_H: f32 = 46.0;

/// Height of a card's content (without the card's own padding).
fn content_h(c: &Ctx, name: &str) -> f32 {
    if is_folded(c, name) {
        return 22.0;
    }
    match name {
        "claude" | "codex" => AI_H,
        "power" => 22.0 + 6.0 + 34.0 + 10.0 + 18.0 + if c.snap.battery.is_some() { 18.0 + BATTERY_H } else { 0.0 },
        "sensors" => 22.0 + 4.0 + sensor_summary(c).len() as f32 * SROW_KV + 2.0,
        "apps" => 22.0 + 4.0 + RAM_USE_H + 30.0 + 18.0 + 26.0 * c.apps.len() as f32 + 8.0 + 32.0 + 22.0,
        _ => 0.0,
    }
}

/// Height of tile row `row`: the battery gets an extra line of words when it has the row to itself.
fn tile_row_h(v: &[&str], row: usize) -> f32 {
    let names = &v[row * 2..(row * 2 + 2).min(v.len())];
    if names == ["battery"] { TILE_H + 24.0 } else { TILE_H }
}

fn tiles_h(v: &[&str]) -> f32 {
    let rows = v.len().div_ceil(2);
    (0..rows).map(|r| tile_row_h(v, r)).sum::<f32>() + (rows as f32 - 1.0).max(0.0) * GAP
}

fn block_h(c: &Ctx, b: &Block) -> f32 {
    match b {
        Block::Card(n) => CP * 2.0 + content_h(c, n),
        Block::Tiles(v) => tiles_h(v),
    }
}

/// The pop-up's layout. Three columns that always keep their place:
///   1. AI usage: Claude and Codex (each card keeps its height with or without data)
///   2. This PC: the hardware tiles, then Power mode with the battery
///   3. Memory (RAM) with its tools, then a short Sensors card
/// `popup.sections` says which parts are shown; their order no longer moves cards around.
/// "All sensors" opens as a sheet over columns 2 and 3, so the pop-up keeps its size.
fn columns<'a>(c: &Ctx<'a>) -> Vec<Vec<&'a str>> {
    let want = |n: &str| c.cfg.popup.sections.iter().any(|s| s == n) && shown(c, n);
    let ai: Vec<&str> = ["claude", "codex"].into_iter().filter(|n| want(n)).collect();
    let power = want("power");
    let mut pc: Vec<&str> = Vec::new();
    for n in ["cpu", "temps", "gpu", "disk", "network"] {
        let on = if n == "temps" { (want("cpu") || want("temps")) && shown(c, "temps") } else { want(n) };
        if on {
            pc.push(n);
        }
    }
    if !power && want("battery") {
        pc.push("battery");
    }
    if power {
        pc.push("power");
    }
    let mut more: Vec<&str> = Vec::new();
    if want("memory") {
        more.push("apps");
    }
    more.push("sensors");
    [ai, pc, more].into_iter().filter(|v| !v.is_empty()).collect()
}

fn column_h(c: &Ctx, names: &[&str]) -> f32 {
    let b = blocks(names);
    b.iter().map(|b| block_h(c, b)).sum::<f32>() + (b.len() as f32 - 1.0).max(0.0) * GAP
}

fn col_width(c: &Ctx) -> f32 {
    c.cfg.popup.width.max(300.0) - PAD * 2.0
}

/// The columns the "All sensors" sheet covers: the last two.
fn sheet_cols(n: usize) -> usize {
    n.min(2)
}

/// Popup size in DIPs. `popup.width` is the width of one column.
pub fn popup_size(c: &Ctx) -> (f32, f32) {
    let cols = columns(c);
    let col_w = col_width(c);
    let n = cols.len() as f32;
    let w = PAD * 2.0 + col_w * n + COL_GAP * (n - 1.0);
    let mut body = cols.iter().map(|k| column_h(c, k)).fold(0.0, f32::max);
    if c.sensors_open {
        let k = sheet_cols(cols.len()) as f32;
        body = body.max(sheet_h(c, col_w * k + COL_GAP * (k - 1.0) - CP * 2.0) + CP * 2.0);
    }
    (w, PAD * 2.0 + body + FOOTER)
}

pub fn popup(p: &mut Painter, c: &Ctx, w: f32, h: f32) {
    let t = theme(c);
    p.fill(rect(0.5, 0.5, w - 0.5, h - 0.5), 12.0, t.bg);
    p.stroke(rect(0.5, 0.5, w - 0.5, h - 0.5), 12.0, t.border, 1.0);
    let col_w = col_width(c);
    let cols = columns(c);
    let first_sheet = cols.len() - sheet_cols(cols.len());
    for (i, names) in cols.iter().enumerate() {
        if c.sensors_open && i >= first_sheet {
            continue;
        }
        let l = PAD + i as f32 * (col_w + COL_GAP);
        column(p, c, &t, names, l, l + col_w, h - PAD - FOOTER);
    }
    if c.sensors_open {
        let l = PAD + first_sheet as f32 * (col_w + COL_GAP);
        let (r, y1) = (w - PAD, h - PAD - FOOTER);
        card(p, &t, l, PAD, r, y1);
        sensors_sheet(p, c, &t, l + CP, PAD + CP, r - CP);
    }
    footer(p, c, &t, w, h);
}

/// Bottom line: a hint on the left, a Settings button on the right.
fn footer(p: &mut Painter, c: &Ctx, t: &Theme, w: f32, h: f32) {
    let fo = fonts(c);
    let cy = h - PAD - 10.0;
    p.text("Click the bar to keep this open", &fo.fsm, PAD + 2.0, cy, t.dim);
    let label = "Settings";
    let tw = p.measure(label, &fo.fsm).0;
    let iw = p.measure("\u{E713}", &fo.ic_sm).0;
    let x1 = w - PAD;
    let x0 = x1 - tw - iw - 26.0;
    let br = rect(x0, cy - 13.0, x1, cy + 13.0);
    p.fill(br, 7.0, if hovered(c, "settings") { t.hover } else { t.card });
    p.text("\u{E713}", &fo.ic_sm, x0 + 10.0, cy, t.dim);
    p.text(label, &fo.fsm, x0 + 16.0 + iw, cy, t.text);
    c.hits.borrow_mut().push(("settings".into(), [br.left, br.top, br.right, br.bottom]));
}

fn card(p: &mut Painter, t: &Theme, l: f32, y0: f32, r: f32, y1: f32) {
    p.fill(rect(l, y0, r, y1), 10.0, t.card);
    p.stroke(rect(l + 0.5, y0 + 0.5, r - 0.5, y1 - 0.5), 10.0, t.card_border, 1.0);
}

/// One column; its last open card stretches down to `bottom`, so all columns end on one line.
#[allow(clippy::too_many_arguments)]
fn column(p: &mut Painter, c: &Ctx, t: &Theme, names: &[&str], l: f32, r: f32, bottom: f32) {
    let bl = blocks(names);
    // the spare room goes to the last open card, so all columns end on one line
    let grow = bl.iter().rposition(|b| matches!(b, Block::Card(n) if !is_folded(c, n)));
    let extra = (bottom - PAD - column_h(c, names)).max(0.0);
    let mut y = PAD;
    for (i, b) in bl.iter().enumerate() {
        if i > 0 {
            y += GAP;
        }
        let mut bh = block_h(c, b);
        if Some(i) == grow {
            bh += extra;
        }
        match b {
            Block::Card(n) => {
                card(p, t, l, y, r, y + bh);
                draw_card(p, c, t, n, l + CP, y + CP, r - CP, y + bh - CP);
            }
            Block::Tiles(v) => {
                let tw = (r - l - GAP) / 2.0;
                let mut row_y = y;
                for (k, n) in v.iter().enumerate() {
                    let row = k / 2;
                    if k > 0 && k % 2 == 0 {
                        row_y += tile_row_h(v, row - 1) + GAP;
                    }
                    let x0 = l + (k % 2) as f32 * (tw + GAP);
                    // an odd last tile takes the whole row
                    let x1 = if k + 1 == v.len() && k % 2 == 0 { r } else { x0 + tw };
                    tile(p, c, t, n, x0, row_y, x1, row_y + tile_row_h(v, row));
                }
            }
        }
        y += bh;
    }
}

/// Section header: icon (or logo) + title on the left, a short summary on the right.
#[allow(clippy::too_many_arguments)]
fn header(p: &mut Painter, c: &Ctx, t: &Theme, fo: &Fonts, l: f32, r: f32, y: f32, icon: &str, title: &str, right: &str, acc: Color) {
    let cy = y + 10.0;
    let iw = draw_icon(p, c, t, fo, icon, l, cy, acc);
    p.text(title, &fo.fb, l + iw + 8.0, cy, t.text);
    p.text_r(right, &fo.f, r - FOLD_W, cy, t.dim);
}

/// An icon-font glyph, or "logo:name" for a vector icon. Returns its width.
#[allow(clippy::too_many_arguments)]
fn draw_icon(p: &mut Painter, c: &Ctx, t: &Theme, fo: &Fonts, icon: &str, x: f32, cy: f32, acc: Color) -> f32 {
    if let Some(n) = icon.strip_prefix("3d:") {
        if icon_style(c) == "classic" {
            return draw_icon(p, c, t, fo, classic_glyph(n), x, cy, acc);
        }
        let sz = 18.0;
        return icon3d(p, &look(c), n, x, cy - sz / 2.0, sz, acc, Live::default());
    }
    match icon.strip_prefix("logo:") {
        Some(name) => {
            let sz = 16.0;
            let col = crate::logo::brand_color(name).unwrap_or(if name == "openai" { t.text } else { acc });
            p.logo(name, x, cy - sz / 2.0, sz, col);
            sz
        }
        None => p.text(icon, &fo.ic, x, cy, acc),
    }
}

// ------------------------------------------------------------------ AI usage

/// Where a limit window stands: how much of its time has passed, and when it
/// would run out at the current pace (only if that is before it resets).
struct Pace {
    elapsed: f32,
    runs_out: Option<i64>,
}

fn pace_of(l: &Option<Limit>, now: i64) -> Option<Pace> {
    let li = l.as_ref()?;
    if !li.pct.is_finite() || li.window_min <= 0 || li.resets_at <= now {
        return None;
    }
    let win = li.window_min * 60;
    let remaining = (li.resets_at - now).min(win);
    let el = win - remaining;
    let runs_out = if li.pct >= 100.0 {
        Some(0)
    } else if el as f64 >= win as f64 * 0.08 && li.pct > 0.0 {
        let secs = ((100.0 - li.pct) / (li.pct / el as f64)) as i64;
        (secs < remaining).then_some(secs)
    } else {
        None
    };
    Some(Pace { elapsed: el as f32 / win as f32, runs_out })
}

/// "3:50 AM" in local time.
fn clock_at(unix: i64) -> String {
    let local = unix + local_offset_secs();
    let (h, m) = (local.div_euclid(3600).rem_euclid(24), local.div_euclid(60).rem_euclid(60));
    let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    format!("{h12}:{m:02} {}", if h < 12 { "AM" } else { "PM" })
}

/// "Resets at 3:50 AM" (session) or "Resets Monday 11:30 PM" (week), like claude.ai.
fn reset_text(li: &Limit, now: i64) -> String {
    if li.resets_at <= now {
        return "Resetting now".into();
    }
    if li.window_min > 0 && li.window_min <= 1440 {
        format!("Resets at {}", clock_at(li.resets_at))
    } else {
        let wd = ((li.resets_at + local_offset_secs()).div_euclid(86400) + 4).rem_euclid(7) as usize; // 1970-01-01 was a Thursday
        format!("Resets {} {}", WEEKDAYS_LONG[wd], clock_at(li.resets_at))
    }
}

/// "today's", "tomorrow's" or "Monday's" (reset).
fn reset_day(at: i64, now: i64) -> String {
    let off = local_offset_secs();
    match (at + off).div_euclid(86400) - (now + off).div_euclid(86400) {
        0 => "today's".into(),
        1 => "tomorrow's".into(),
        _ => format!("{}'s", WEEKDAYS_LONG[((at + off).div_euclid(86400) + 4).rem_euclid(7) as usize]),
    }
}

/// "Current session" for windows of a day or less, "This week" for the weekly one.
fn limit_name(lim: &Option<Limit>, fallback: &str) -> String {
    match lim.as_ref().map_or(0, |l| l.window_min) {
        1..=1440 => "Current session".into(),
        10080 => "This week".into(),
        _ => fallback.to_string(),
    }
}

/// One plain-words answer for the whole card, judged the way claude.ai does it:
/// a limit that is used up comes first, otherwise the pace of the longest (weekly) limit.
fn verdict(c: &Ctx, t: &Theme, lims: &[(String, &Option<Limit>)]) -> (Color, String) {
    let known: Vec<Limit> = lims.iter().filter_map(|(_, l)| (*l).clone()).filter(|l| l.pct.is_finite()).collect();
    if known.is_empty() {
        return (t.dim, "Waiting for limit data".into());
    }
    if let Some(l) = known.iter().find(|l| l.pct >= 100.0) {
        let which = if l.window_min > 0 && l.window_min <= 1440 { "Session" } else { "Weekly" };
        let back = reset_text(l, c.now).replacen("Resets", "resets", 1);
        return (c.crit(), format!("{which} limit reached · {back}"));
    }
    let long = known.iter().max_by_key(|l| l.window_min).unwrap().clone();
    let resets_at = long.resets_at;
    let weekly = long.window_min > 1440;
    match pace_of(&Some(long), c.now).and_then(|p| p.runs_out) {
        Some(secs) if weekly => (c.warn(), format!("At this pace the week runs out in {}", fmt_dur(secs))),
        _ if resets_at > c.now => (green(), format!("On track · room to spare at {} reset", reset_day(resets_at, c.now))),
        _ => (green(), "On track".into()),
    }
}

/// Height of one limit row (name and reset time on two lines, like claude.ai).
const LIMIT_ROW_H: f32 = 40.0;

#[allow(clippy::too_many_arguments)]
fn limit_row(p: &mut Painter, c: &Ctx, t: &Theme, fo: &Fonts, l: f32, r: f32, y: f32, name: &str, lim: &Option<Limit>, acc: Color) {
    let known = lim.as_ref().is_some_and(|li| li.pct.is_finite());
    let pct = lim.as_ref().map_or(0.0, |li| if li.pct.is_finite() { li.pct } else { 0.0 });
    p.text(&limit_name(lim, name), &fo.f, l, y + 11.0, t.text);
    let reset = lim.as_ref().map_or("—".to_string(), |li| reset_text(li, c.now));
    p.text(&reset, &fo.fsm, l, y + 29.0, t.dim);
    let cy = y + 20.0;
    let bar_l = l + 136.0;
    let bar_r = r - 76.0;
    // same colour steps as claude.ai: brand colour, then amber, then red
    let col = if pct >= 90.0 { c.crit() } else if pct >= 70.0 { c.warn() } else { acc };
    p.progress(rect(bar_l, cy - 3.0, bar_r, cy + 3.0), pct as f32 / 100.0, col, t.track);
    // the marker shows how much of the window's time has passed:
    // a bar ahead of the marker means using faster than the limit allows
    if let Some(pc) = pace_of(lim, c.now) {
        let x = bar_l + (bar_r - bar_l) * pc.elapsed;
        p.fill(rect(x - 1.0, cy - 7.0, x + 1.0, cy + 7.0), 1.0, with_alpha(t.text, 0.85));
    }
    let txt = if known { format!("{pct:.0}% used") } else { "--% used".into() };
    p.text_r(&txt, &fo.f, r, cy, t.dim);
}

#[allow(clippy::too_many_arguments)]
fn ai_card(
    p: &mut Painter,
    c: &Ctx,
    t: &Theme,
    l: f32,
    y0: f32,
    r: f32,
    y1: f32,
    (logo, title, right): (&str, &str, &str),
    found: bool,
    empty: &str,
    lims: &[(String, &Option<Limit>)],
    source: &str,
    (id, hourly, daily, monthly): (&str, &[f32], &[f32], &[f32]),
    acc: Color,
) {
    let fo = fonts(c);
    let mut y = y0;
    header(p, c, t, &fo, l, r, y, logo, title, right, acc);
    y += 22.0;
    if !found {
        // keeps its full height, so the pop-up does not move once there is data
        let w = p.measure(empty, &fo.f).0;
        p.text(empty, &fo.f, (l + r - w) / 2.0, y0 + AI_H / 2.0, t.dim);
        return;
    }
    // the answer first: is everything fine?
    let (vc, msg) = verdict(c, t, lims);
    let cy = y + 13.0;
    p.fill(rect(l, y + 1.0, r, y + 25.0), 7.0, with_alpha(vc, 0.12));
    p.fill(rect(l + 9.0, cy - 4.0, l + 17.0, cy + 4.0), 4.0, vc);
    p.text(&msg, &fo.f, l + 25.0, cy, t.text);
    y += 28.0;
    for (name, lim) in lims {
        limit_row(p, c, t, &fo, l, r, y, name, lim, acc);
        y += LIMIT_ROW_H;
    }
    // where the numbers come from, and what the marker means
    let cy = y + 9.0;
    p.text(source, &fo.fsm, l, cy, t.dim);
    let lw = p.text_r("time passed", &fo.fsm, r, cy, t.dim);
    let x = r - lw - 8.0;
    p.fill(rect(x - 1.0, cy - 6.0, x + 1.0, cy + 6.0), 1.0, with_alpha(t.text, 0.85));
    y += 18.0;
    p.fill(rect(l, y + 5.5, r, y + 6.5), 0.0, t.faint);
    y += 12.0;
    let detail = |view: u8, i: usize| {
        let v = match view {
            0 => hourly.get(i),
            1 => daily.get(i),
            _ => monthly.get(i),
        };
        format!("{} tokens", fmt_tokens(v.copied().unwrap_or(0.0) as f64))
    };
    usage_chart(p, c, t, l, r, y, y1 - y, id, (hourly, daily, monthly), &|v| fmt_tokens(v), &detail, acc);
}

#[allow(clippy::too_many_arguments)]
fn draw_card(p: &mut Painter, c: &Ctx, t: &Theme, name: &str, l: f32, y: f32, r: f32, y1: f32) {
    let fo = fonts(c);
    let s = c.snap;
    if FOLDABLE.contains(&name) {
        // the chevron folds the card to its header line; folded, the whole line opens it
        let folded = is_folded(c, name);
        let id = format!("fold:{}", if name == "apps" { "memory" } else { name });
        let cy = y + 10.0;
        let br = rect(r - 20.0, cy - 11.0, r + 4.0, cy + 11.0);
        let over = hovered(c, &id);
        if over {
            p.fill(br, 6.0, t.hover);
        }
        let glyph = if folded { "\u{E70D}" } else { "\u{E70E}" };
        let gw = p.measure(glyph, &fo.ic_sm).0;
        p.text(glyph, &fo.ic_sm, br.left + (br.right - br.left - gw) / 2.0, cy, if over { t.text } else { t.dim });
        let hit = if folded { [l - CP, y - CP, r + CP, y + 22.0 + CP] } else { [br.left, br.top, br.right, br.bottom] };
        c.hits.borrow_mut().push((id, hit));
        if folded {
            folded_head(p, c, t, &fo, name, l, y, r);
            return;
        }
    }
    match name {
        "sensors" => sensors_short(p, c, t, l, y, r),
        "claude" => {
            let u = &c.usage.claude;
            let acc = accent_of(c, "claude", rgba(232, 130, 95, 1.0));
            let src = source_line(c.now, u.live_at, &u.live_note, "saved copy from Claude Code");
            let lims = [("5 hours".to_string(), &u.limit_5h), ("Weekly".to_string(), &u.limit_7d)];
            ai_card(
                p,
                c,
                t,
                l,
                y,
                r,
                y1,
                ("logo:claude", "Claude Code", &u.top_model),
                u.found,
                "No Claude Code activity found",
                &lims,
                &src,
                ("claude", &u.hourly_tokens, &u.daily_tokens, &u.monthly_tokens),
                acc,
            );
        }
        "codex" => {
            let u = &c.usage.codex;
            let acc = accent_of(c, "codex", rgba(138, 180, 248, 1.0));
            let src = source_line(c.now, u.live_at, &u.live_note, "from Codex logs");
            let lims = [(window_name(&u.primary, "5 hours"), &u.primary), (window_name(&u.secondary, "Weekly"), &u.secondary)];
            ai_card(p, c, t, l, y, r, y1, ("logo:openai", "Codex", &u.plan), u.found, "No Codex activity found", &lims, &src, ("codex", &u.hourly, &u.daily, &u.monthly), acc);
        }
        "power" => {
            // One control: the buttons set the mode for the power source you are on now,
            // and InfoBar remembers that choice for this source.
            let cur = s.power;
            let source = match s.battery {
                Some((_, true)) => "Plugged in".to_string(),
                Some((_, false)) => "On battery".to_string(),
                None => String::new(),
            };
            let (glyph, gcol) = match cur {
                Some(i) => (POWER_ICONS[i.min(2)], power_color(i)),
                None => (POWER_ICONS[2], t.dim),
            };
            let mut y = y;
            header(p, c, t, &fo, l, r, y, glyph, "Power mode", &source, gcol);
            y += 22.0 + 6.0;
            // segmented control: one track, the chosen mode lit in its own colour
            let n = crate::power::MODES.len();
            p.fill(rect(l, y, r, y + 34.0), 9.0, t.track);
            let sw = (r - l - 6.0) / n as f32;
            for (i, m) in crate::power::MODES.iter().enumerate() {
                let x0 = l + 3.0 + i as f32 * sw;
                let br = rect(x0, y + 3.0, x0 + sw, y + 31.0);
                let id = format!("power:{i}");
                let on = cur == Some(i);
                if on {
                    p.fill(br, 7.0, power_color(i));
                } else if hovered(c, &id) {
                    p.fill(br, 7.0, t.hover);
                }
                let tc = if on { rgba(20, 20, 20, 1.0) } else { t.text };
                let tw = p.measure(m.0, &fo.btn).0;
                p.text(m.0, &fo.btn, x0 + (sw - tw) / 2.0, y + 17.0, tc);
                c.hits.borrow_mut().push((id, [br.left, br.top, br.right, br.bottom]));
            }
            y += 34.0 + 10.0;
            let meaning = match cur {
                Some(0) => "Saves battery. Cooler and quieter, a little slower.",
                Some(1) => "Balances speed and battery. Best for most use.",
                Some(2) => "Fastest. Uses more battery and makes more heat.",
                _ => "Windows is not reporting a power mode.",
            };
            p.text(meaning, &fo.f, l, y + 9.0, t.text);
            y += 18.0;
            if let Some((_, pl)) = s.battery {
                let name = |key: &str| crate::power::index_of(key).map_or("not set", |i| crate::power::MODES[i].0);
                let other = if pl {
                    format!("On battery it switches to {}", name(&c.cfg.power.on_battery))
                } else {
                    format!("When plugged in it switches to {}", name(&c.cfg.power.on_ac))
                };
                p.text(&other, &fo.fsm, l, y + 9.0, t.dim);
            }
            if let Some((pct, ch)) = s.battery {
                // the battery, in the same card as the power mode
                y += 18.0 + 12.0;
                p.fill(rect(l, y, r, y + 1.0), 0.0, t.faint);
                y += 12.0;
                let (unit, sentence) = battery_words(c);
                let low = !ch && pct <= 20.0;
                let vcol = if !ch && pct <= 10.0 { c.crit() } else if low { c.warn() } else { t.text };
                let cy = y + 16.0;
                let iw = if icon_style(c) == "classic" {
                    p.text(&battery_glyph(pct, ch), &fo.ic, l, cy, accent_of(c, "battery", green()))
                } else {
                    icon3d(p, &look(c), "battery", l, cy - 12.0, 24.0, accent_of(c, "battery", green()), battery_live(c))
                };
                let bw = p.text(&format!("{pct:.0}%"), &fo.big, l + iw + 10.0, cy, vcol);
                if !unit.is_empty() {
                    p.text(&unit, &fo.fsm, l + iw + 10.0 + bw + 6.0, cy + 3.0, t.dim);
                }
                let d = match s.bat_watts {
                    Some(w) if w > 0.05 => format!("Charging {w:.1} W"),
                    Some(w) if w < -0.05 => format!("Using {:.1} W", -w),
                    _ => String::new(),
                };
                p.text_r(&d, &fo.fsm, r, cy, t.dim);
                y += 36.0;
                let bar_c = if vcol == t.text { battery_fill(c, 100.0) } else { vcol };
                p.progress(rect(l, y, r, y + 6.0), pct as f32 / 100.0, bar_c, t.track);
                y += 14.0;
                p.text(&sentence, &fo.fsm, l, y + 9.0, t.dim);
            }
        }
        "apps" => {
            let acc = accent_of(c, "ram", rgba(255, 122, 102, 1.0));
            let free = (s.ram_total_gb - s.ram_used_gb).max(0.0);
            let mut y = y;
            header(p, c, t, &fo, l, r, y, "3d:ram", "Memory (RAM)", &format!("{free:.1} of {:.0} GB free", s.ram_total_gb), acc);
            y += 22.0 + 4.0;
            {
                let vcol = if s.ram_pct >= 90.0 { c.crit() } else if s.ram_pct >= 80.0 { c.warn() } else { t.text };
                let cy = y + 16.0;
                let bw = p.text(&format!("{:.0}%", s.ram_pct), &fo.big, l, cy, vcol);
                let uw = p.text("used", &fo.fsm, l + bw + 6.0, cy + 3.0, t.dim);
                p.text(&format!("{:.1} of {:.0} GB", s.ram_used_gb, s.ram_total_gb), &fo.fsm, l + bw + 6.0 + uw + 12.0, cy + 3.0, t.dim);
                let hist: Vec<f32> = c.hist.ram.buf.iter().copied().collect();
                let gl = (l + (r - l) * 0.58).max(l + bw + uw + 120.0);
                p.graph(rect(gl, y + 2.0, r, y + 34.0), &hist, 100.0, acc, 1.5);
                y += RAM_USE_H - 4.0;
            }
            // what the number means for you, in plain words
            // same steps as the Memory tile: amber from 80%, red from 90%
            let (vc, msg) = if s.ram_pct >= 90.0 {
                (c.crit(), "Almost full · your PC may slow down")
            } else if s.ram_pct >= 80.0 {
                (c.warn(), "Getting full · close apps you don't need")
            } else {
                (green(), "Enough free · apps have room to run")
            };
            let cy = y + 12.0;
            p.fill(rect(l, y, r, y + 24.0), 7.0, with_alpha(vc, 0.12));
            p.fill(rect(l + 9.0, cy - 4.0, l + 17.0, cy + 4.0), 4.0, vc);
            p.text(msg, &fo.f, l + 25.0, cy, t.text);
            y += 30.0;
            p.text("Apps using the most", &fo.fsm, l, y + 8.0, t.dim);
            y += 18.0;
            let maxb = c.apps.iter().map(|a| a.bytes).max().unwrap_or(1).max(1);
            let bw = 58.0;
            let size_r = r - bw - 10.0;
            let red = c.crit();
            for a in c.apps {
                let cy = y + 13.0;
                p.text(&a.name, &fo.f, l, cy, t.text);
                // a small bar so the apps are easy to compare at a glance
                let (bl, br_) = (l + 112.0, size_r - 64.0);
                if br_ > bl {
                    p.progress(rect(bl, cy - 2.5, br_, cy + 2.5), a.bytes as f32 / maxb as f32, with_alpha(acc, 0.9), t.track);
                }
                p.text_r(&gb_or_mb(a.bytes), &fo.f, size_r, cy, t.dim);
                if a.closable {
                    let id = format!("close:{}", a.exe);
                    let br = rect(r - bw, y + 3.0, r, y + 23.0);
                    let sure = c.confirm == Some(a.exe.as_str());
                    let (bg, tc) = if sure {
                        (red, rgba(20, 20, 20, 1.0))
                    } else if hovered(c, &id) {
                        (with_alpha(red, 0.22), t.text)
                    } else {
                        (t.track, t.text)
                    };
                    p.fill(br, 6.0, bg);
                    let label = if sure { "Sure?" } else { "Close" };
                    let tw = p.measure(label, &fo.btn).0;
                    p.text(label, &fo.btn, br.left + (bw - tw) / 2.0, cy, tc);
                    c.hits.borrow_mut().push((id, [br.left, br.top, br.right, br.bottom]));
                }
                y += 26.0;
            }
            y += 8.0;
            // "Free up memory": trims idle memory from background apps
            let busy = c.boost.as_deref() == Some(FREEING);
            let br = rect(l, y, r, y + 32.0);
            let bg = if busy {
                t.track
            } else if hovered(c, "boost") {
                acc
            } else {
                with_alpha(acc, 0.85)
            };
            p.fill(br, 8.0, bg);
            let label = if busy { FREEING } else { "Free up memory" };
            let tw = p.measure(label, &fo.btn).0;
            p.text(label, &fo.btn, l + ((r - l) - tw) / 2.0, y + 16.0, if busy { t.dim } else { rgba(20, 20, 20, 1.0) });
            if !busy {
                c.hits.borrow_mut().push(("boost".into(), [br.left, br.top, br.right, br.bottom]));
            }
            y += 32.0;
            let (note, col) = match c.boost.as_deref() {
                Some(b) if !busy => (b, t.text),
                _ => ("Frees idle memory from background apps. Nothing closes.", t.dim),
            };
            p.text(note, &fo.fsm, l, y + 12.0, col);
        }
        _ => {}
    }
}

// ------------------------------------------------------------------ all sensors

/// One line of the "All sensors" card.
enum SRow {
    Head(&'static str),
    Kv(&'static str, String),
    Cores(Vec<f32>),
}

/// Every reading InfoBar has, grouped, in plain words.
fn sensor_rows(c: &Ctx) -> Vec<SRow> {
    let s = c.snap;
    let mut v = Vec::new();
    let gb = |b: u64| b as f64 / 1_073_741_824.0;

    v.push(SRow::Head("Processor (CPU)"));
    if let Some(t) = s.cpu_temp {
        v.push(SRow::Kv("Whole chip", format!("{t:.0} °C")));
    }
    if let Some(t) = s.cpu_temp_max {
        v.push(SRow::Kv("Hottest core", format!("{t:.0} °C")));
    }
    if !s.core_temps.is_empty() {
        v.push(SRow::Cores(s.core_temps.clone()));
    }
    v.push(SRow::Kv("Load", format!("{:.0}%", s.cpu)));
    v.push(SRow::Kv("Speed", format!("{:.2} GHz", s.cpu_ghz)));
    if let Some(w) = s.cpu_watts {
        v.push(SRow::Kv("Power", format!("{w:.1} W")));
    }
    if let Some(vo) = s.cpu_volts {
        v.push(SRow::Kv("Voltage", format!("{vo:.3} V")));
    }
    if s.cpu_temp.is_none() {
        v.push(SRow::Kv("Temperatures", "run install-sensors.ps1".into()));
    }

    if let Some(t) = s.board_temp {
        v.push(SRow::Head("Motherboard"));
        v.push(SRow::Kv("Chipset (PCH)", format!("{t:.0} °C")));
    }

    if let Some((pct, ch)) = s.battery {
        v.push(SRow::Head("Battery"));
        let charge = match (s.bat_wh_now, s.bat_wh_full) {
            (Some(n), Some(f)) => format!("{pct:.0}% · {n:.1} / {f:.1} Wh"),
            _ => format!("{pct:.0}%"),
        };
        v.push(SRow::Kv("Charge", charge));
        if let Some(w) = s.bat_watts {
            let txt = if w > 0.05 {
                format!("charging at {w:.1} W")
            } else if w < -0.05 {
                format!("using {:.1} W", -w)
            } else if ch {
                "plugged in, resting".into()
            } else {
                "0 W".into()
            };
            v.push(SRow::Kv("Power", txt));
        }
        if let (Some(f), Some(d)) = (s.bat_wh_full, s.bat_wh_design) {
            v.push(SRow::Kv("Health", format!("{:.0}% of new", f / d * 100.0)));
            v.push(SRow::Kv("Holds now / new", format!("{f:.1} / {d:.1} Wh")));
        }
        if let Some(n) = s.bat_cycles {
            v.push(SRow::Kv("Charge cycles", n.to_string()));
        }
        if let Some(vo) = s.bat_volts {
            v.push(SRow::Kv("Voltage", format!("{vo:.2} V")));
        }
    }

    v.push(SRow::Head("Memory and storage"));
    v.push(SRow::Kv("Memory in use", format!("{:.1} / {:.0} GB", s.ram_used_gb, s.ram_total_gb)));
    if let Some((free, total)) = s.disk_free {
        v.push(SRow::Kv("Drive C: free", format!("{:.0} of {:.0} GB", gb(free), gb(total))));
    }
    v.push(SRow::Kv("Disk read", fmt_rate(s.disk_read)));
    v.push(SRow::Kv("Disk write", fmt_rate(s.disk_write)));

    v.push(SRow::Head("Graphics and network"));
    if let Some(g) = s.gpu {
        v.push(SRow::Kv("Graphics load", format!("{g:.0}%")));
    }
    if let Some(t) = s.gpu_temp {
        v.push(SRow::Kv("Graphics temp", format!("{t:.0} °C")));
    }
    v.push(SRow::Kv("Download", format!("{} MB/s", mb(s.net_down))));
    v.push(SRow::Kv("Upload", format!("{} MB/s", mb(s.net_up))));
    if s.uptime > 0 {
        v.push(SRow::Kv("PC on for", fmt_dur(s.uptime as i64)));
    }
    v
}

const SROW_HEAD: f32 = 28.0;
const SROW_KV: f32 = 20.0;
/// Core chips per row (each column of the card is about half the card wide).
const CORE_COLS: usize = 3;
const CORE_H: f32 = 26.0;
const SENS_GAP: f32 = 20.0;

fn srow_h(r: &SRow) -> f32 {
    match r {
        SRow::Head(_) => SROW_HEAD,
        SRow::Kv(..) => SROW_KV,
        SRow::Cores(v) => v.len().div_ceil(CORE_COLS) as f32 * CORE_H + 4.0,
    }
}

/// The groups (each starts with a heading), in two columns when `split`; each group
/// goes to the shorter column.
fn sensor_columns(c: &Ctx, split: bool) -> [Vec<SRow>; 2] {
    let mut groups: Vec<Vec<SRow>> = Vec::new();
    for r in sensor_rows(c) {
        if matches!(r, SRow::Head(_)) || groups.is_empty() {
            groups.push(Vec::new());
        }
        groups.last_mut().unwrap().push(r);
    }
    let mut cols: [Vec<SRow>; 2] = [Vec::new(), Vec::new()];
    let mut h = [0.0f32; 2];
    for g in groups {
        let gh: f32 = g.iter().map(srow_h).sum();
        let i = if split && h[1] < h[0] { 1 } else { 0 };
        h[i] += gh;
        cols[i].extend(g);
    }
    cols
}

/// Two columns of sensors when the sheet is wide enough.
fn sheet_split(w: f32) -> bool {
    w >= 520.0
}

/// Height of the "All sensors" sheet's content for an inner width `w`.
fn sheet_h(c: &Ctx, w: f32) -> f32 {
    let cols = sensor_columns(c, sheet_split(w));
    22.0 + cols.iter().map(|v| v.iter().map(srow_h).sum::<f32>()).fold(0.0, f32::max) + 4.0
}

/// The readings the tiles and cards above do not show, for the short Sensors card.
fn sensor_summary(c: &Ctx) -> Vec<(&'static str, String)> {
    let s = c.snap;
    let mut v = Vec::new();
    if let Some(t) = s.cpu_temp_max {
        v.push(("Hottest core", format!("{t:.0} °C")));
    }
    match (s.cpu_watts, s.cpu_volts) {
        (Some(w), Some(vo)) => v.push(("CPU power", format!("{w:.1} W · {vo:.2} V"))),
        (Some(w), None) => v.push(("CPU power", format!("{w:.1} W"))),
        _ => {}
    }
    if let Some(t) = s.board_temp {
        v.push(("Chipset (PCH)", format!("{t:.0} °C")));
    }
    if let Some(t) = s.gpu_temp {
        v.push(("Graphics temp", format!("{t:.0} °C")));
    }
    if let (Some(f), Some(d)) = (s.bat_wh_full, s.bat_wh_design) {
        if d > 0.0 {
            v.push(("Battery health", format!("{:.0}% of new", f / d * 100.0)));
        }
    }
    if let Some((free, total)) = s.disk_free {
        let gb = |b: u64| b as f64 / 1_073_741_824.0;
        v.push(("Drive C: free", format!("{:.0} of {:.0} GB", gb(free), gb(total))));
    }
    if s.uptime > 0 {
        v.push(("PC on for", fmt_dur(s.uptime as i64)));
    }
    if s.cpu_temp.is_none() {
        v.push(("Temperatures", "run install-sensors.ps1".into()));
    }
    v
}

/// Header of the Sensors card and sheet; the whole line is the button.
fn sensors_head(p: &mut Painter, c: &Ctx, t: &Theme, fo: &Fonts, l: f32, y0: f32, r: f32, title: &str, action: &str, glyph: &str) {
    let cy = y0 + 10.0;
    let over = hovered(c, "sensors");
    let iw = draw_icon(p, c, t, fo, "\u{E9D9}", l, cy, rgba(154, 160, 166, 1.0));
    p.text(title, &fo.fb, l + iw + 8.0, cy, t.text);
    let col = if over { t.text } else { t.dim };
    let cw = p.text_r(glyph, &fo.ic_sm, r, cy, col);
    p.text_r(action, &fo.f, r - cw - 6.0, cy, col);
    c.hits.borrow_mut().push(("sensors".into(), [l - CP, y0 - CP, r + CP, y0 + 22.0]));
}

/// A folded card: its header, with the one number that matters on the right.
#[allow(clippy::too_many_arguments)]
fn folded_head(p: &mut Painter, c: &Ctx, t: &Theme, fo: &Fonts, name: &str, l: f32, y: f32, r: f32) {
    let s = c.snap;
    let now = c.now;
    let (icon, title, summary, acc): (String, &str, String, Color) = match name {
        "claude" => {
            let u = &c.usage.claude;
            let sum = format!("{} · {}", limit_short(&u.limit_5h, 300, now), limit_short(&u.limit_7d, 10080, now));
            ("logo:claude".into(), "Claude Code", sum, accent_of(c, "claude", rgba(232, 130, 95, 1.0)))
        }
        "codex" => {
            let u = &c.usage.codex;
            let sum = format!("{} · {}", limit_short(&u.primary, 300, now), limit_short(&u.secondary, 10080, now));
            ("logo:openai".into(), "Codex", sum, accent_of(c, "codex", rgba(138, 180, 248, 1.0)))
        }
        "power" => {
            let mode = s.power.map_or("--", |i| crate::power::MODES[i.min(2)].0);
            let bat = s.battery.map(|(pc, _)| format!(" · battery {pc:.0}%")).unwrap_or_default();
            let i = s.power.unwrap_or(2).min(2);
            (POWER_ICONS[i].into(), "Power mode", format!("{mode}{bat}"), s.power.map_or(t.dim, power_color))
        }
        "apps" => ("3d:ram".into(), "Memory (RAM)", format!("{:.0}% used", s.ram_pct), accent_of(c, "ram", rgba(255, 122, 102, 1.0))),
        _ => return,
    };
    header(p, c, t, fo, l, r, y, &icon, title, &summary, acc);
}

/// Short Sensors card: the few readings not shown elsewhere, and the way to all of them.
fn sensors_short(p: &mut Painter, c: &Ctx, t: &Theme, l: f32, y0: f32, r: f32) {
    let fo = fonts(c);
    sensors_head(p, c, t, &fo, l, y0, r, "Sensors", "All sensors", "\u{E76C}");
    let mut y = y0 + 22.0 + 4.0;
    for (k, v) in sensor_summary(c) {
        p.text(k, &fo.f, l, y + 10.0, t.dim);
        p.text_r(&v, &fo.f, r, y + 10.0, t.text);
        y += SROW_KV;
    }
}

/// "All sensors": every reading, as a sheet over the right-hand columns.
fn sensors_sheet(p: &mut Painter, c: &Ctx, t: &Theme, l: f32, y0: f32, r: f32) {
    let fo = fonts(c);
    sensors_head(p, c, t, &fo, l, y0, r, "All sensors", "Close", "\u{E711}");
    let split = sheet_split(r - l);
    let colw = if split { (r - l - SENS_GAP) / 2.0 } else { r - l };
    for (ci, rows) in sensor_columns(c, split).into_iter().enumerate() {
        let (l, r) = (l + ci as f32 * (colw + SENS_GAP), l + ci as f32 * (colw + SENS_GAP) + colw);
        let mut y = y0 + 22.0;
        for row in rows {
            let h = srow_h(&row);
            match row {
                SRow::Head(name) => {
                    p.fill(rect(l, y + 6.0, r, y + 7.0), 0.0, t.faint);
                    p.text(name, &fo.fb, l, y + 18.0, t.text);
                }
                SRow::Kv(k, v) => {
                    p.text(k, &fo.f, l, y + 10.0, t.dim);
                    p.text_r(&v, &fo.f, r, y + 10.0, t.text);
                }
                SRow::Cores(temps) => {
                    // one small chip per CPU thread, coloured by its temperature
                    let gap = 6.0;
                    let cw = (r - l - gap * (CORE_COLS as f32 - 1.0)) / CORE_COLS as f32;
                    for (i, tc) in temps.iter().enumerate() {
                        let x = l + (i % CORE_COLS) as f32 * (cw + gap);
                        let yy = y + 2.0 + (i / CORE_COLS) as f32 * CORE_H;
                        let col = if *tc >= 95.0 {
                            c.crit()
                        } else if *tc >= 80.0 {
                            c.warn()
                        } else {
                            rgba(255, 140, 66, 1.0)
                        };
                        p.fill(rect(x, yy, x + cw, yy + CORE_H - 4.0), 5.0, with_alpha(col, 0.16));
                        p.text(&format!("{}", i + 1), &fo.fsm, x + 6.0, yy + (CORE_H - 4.0) / 2.0, t.dim);
                        p.text_r(&format!("{tc:.0}°"), &fo.fsm, x + cw - 6.0, yy + (CORE_H - 4.0) / 2.0, t.text);
                    }
                }
            }
            y += h;
        }
    }
}

// ------------------------------------------------------------------ battery words

/// The battery's power, explained: what the number means right now.
fn battery_words(c: &Ctx) -> (String, String) {
    let s = c.snap;
    let Some((pct, ch)) = s.battery else { return (String::new(), String::new()) };
    let w = s.bat_watts.unwrap_or(0.0);
    let health = match (s.bat_wh_full, s.bat_wh_design) {
        (Some(f), Some(d)) if d > 0.0 => format!(" · health {:.0}%", (f / d * 100.0).min(100.0)),
        _ => String::new(),
    };
    if w > 0.05 {
        // charging: how fast, and when it will be full
        let speed = if w >= 25.0 {
            "Fast charging"
        } else if w >= 10.0 {
            "Normal charging"
        } else {
            "Slow charging (normal near full or when busy)"
        };
        let unit = match (s.bat_wh_now, s.bat_wh_full) {
            (Some(n), Some(f)) if f > n => format!("full in {}", fmt_dur(((f - n) / w * 3600.0) as i64)),
            _ => "charging".into(),
        };
        (unit, format!("{speed}{health}"))
    } else if w < -0.05 || !ch {
        // on battery: how hard the laptop is working, and how long it lasts
        let d = -w;
        let load = if d < 8.0 {
            "Light use · battery lasts long"
        } else if d < 20.0 {
            "Normal use"
        } else {
            "Heavy use · battery drains fast"
        };
        let unit = s.bat_left.map(|secs| format!("{} left", fmt_dur(secs))).unwrap_or_default();
        (unit, format!("{load}{health}"))
    } else {
        let _ = pct;
        ("plugged in".into(), format!("Resting: full or paused to protect the battery{health}"))
    }
}

// ------------------------------------------------------------------ hardware tiles

/// One hardware tile: name and detail on top, the main number large, recent history below.
#[allow(clippy::too_many_arguments)]
fn tile(p: &mut Painter, c: &Ctx, t: &Theme, name: &str, x0: f32, y0: f32, x1: f32, y1: f32) {
    card(p, t, x0, y0, x1, y1);
    let fo = fonts(c);
    let s = c.snap;
    let hs = c.hist;
    let (l, r) = (x0 + 12.0, x1 - 12.0);
    // colour of the main number: normal, then amber, then red
    let level = |v: f64, warn: f64, crit: f64| if v >= crit { c.crit() } else if v >= warn { c.warn() } else { t.text };
    let gr = rect(l, y1 - 30.0, r, y1 - 10.0);
    let hist = |h: &Ring| h.buf.iter().copied().collect::<Vec<f32>>();

    let (icon, title, acc, big, unit, detail, vcol): (String, &str, Color, String, String, String, Color) = match name {
        "cpu" => {
            let acc = accent_of(c, "cpu", rgba(76, 194, 255, 1.0));
            let d = format!("{:.2} GHz", s.cpu_ghz);
            // power and voltage from the sensor helper, next to the big number
            let unit = match (s.cpu_watts, s.cpu_volts) {
                (Some(w), Some(v)) => format!("{w:.1} W · {v:.2} V"),
                (Some(w), None) => format!("{w:.1} W"),
                _ => String::new(),
            };
            p.graph(gr, &hist(&hs.cpu), 100.0, acc, 1.5);
            ("3d:cpu".into(), "CPU", acc, format!("{:.0}%", s.cpu), unit, d, level(s.cpu, 75.0, 90.0))
        }
        "temps" => {
            let acc = accent_of(c, "cpu_temp", rgba(255, 140, 66, 1.0));
            p.graph(gr, &hist(&hs.temp), 100.0, acc, 1.5);
            let d = s.board_temp.map(|b| format!("Board {b:.0}°C")).unwrap_or_default();
            let (big, vcol) = match s.cpu_temp {
                Some(tc) => (format!("{tc:.0}°C"), level(tc, 80.0, 95.0)),
                None => ("--".into(), t.dim),
            };
            ("3d:thermo".into(), "Temp", acc, big, "CPU".into(), d, vcol)
        }
        "memory" => {
            let acc = accent_of(c, "ram", rgba(255, 122, 102, 1.0));
            p.graph(gr, &hist(&hs.ram), 100.0, acc, 1.5);
            let d = format!("{:.1} of {:.0} GB", s.ram_used_gb, s.ram_total_gb);
            ("3d:ram".into(), "Memory", acc, format!("{:.0}%", s.ram_pct), "used".into(), d, level(s.ram_pct, 80.0, 90.0))
        }
        "gpu" => {
            let acc = accent_of(c, "gpu", rgba(108, 203, 95, 1.0));
            let g = s.gpu.unwrap_or(0.0);
            p.graph(gr, &hist(&hs.gpu), 100.0, acc, 1.5);
            let d = s.gpu_temp.map(|tc| format!("{tc:.0}°C")).unwrap_or_default();
            ("3d:gpu".into(), "Graphics", acc, format!("{g:.0}%"), String::new(), d, level(g, 75.0, 90.0))
        }
        "disk" => {
            let acc = accent_of(c, "disk", rgba(247, 163, 92, 1.0));
            p.graph(gr, &hist(&hs.disk), 100.0, acc, 1.5);
            let short = |b: f64| fmt_rate(b).trim_end_matches("/s").to_string();
            let d = format!("R {} · W {}", short(s.disk_read), short(s.disk_write));
            ("3d:folder".into(), "Disk", acc, format!("{:.0}%", s.disk_busy), "busy".into(), d, level(s.disk_busy, 75.0, 90.0))
        }
        "network" => {
            let acc = accent_of(c, "net", rgba(95, 212, 196, 1.0));
            let up_c = rgba(255, 143, 177, 1.0);
            let max = hs.down.max().max(hs.up.max()).max(10_000.0) * 1.1;
            p.graph(gr, &hist(&hs.down), max, acc, 1.5);
            p.graph(gr, &hist(&hs.up), max, up_c, 1.2);
            let d = format!("↑ {} MB/s", mb(s.net_up));
            ("3d:net".into(), "Network", acc, mb(s.net_down), "MB/s ↓".into(), d, t.text)
        }
        "battery" => {
            let Some((pct, ch)) = s.battery else { return };
            let acc = accent_of(c, "battery", rgba(108, 203, 95, 1.0));
            let vcol = if ch {
                t.text
            } else if pct <= 10.0 {
                c.crit()
            } else if pct <= 20.0 {
                c.warn()
            } else {
                t.text
            };
            let bar_c = if vcol == t.text { acc } else { vcol };
            // same place as the other tiles' bars; a tall tile adds one plain-words line below
            let by = y0 + TILE_H - 22.0;
            p.progress(rect(l, by, r, by + 6.0), pct as f32 / 100.0, bar_c, t.track);
            let (unit, sentence) = battery_words(c);
            if y1 - y0 > TILE_H + 1.0 && !sentence.is_empty() {
                let fo = fonts(c);
                p.text(&sentence, &fo.fsm, l, by + 24.0, t.dim);
            }
            let d = match s.bat_watts {
                Some(w) if w > 0.05 => format!("Charging {w:.1} W"),
                Some(w) if w < -0.05 => format!("Using {:.1} W", -w),
                _ => String::new(),
            };
            ("3d:battery".into(), "Battery", acc, format!("{pct:.0}%"), unit, d, vcol)
        }
        _ => return,
    };
    let cy = y0 + 18.0;
    let iw = match icon.strip_prefix("3d:") {
        Some(n) if icon_style(c) != "classic" => {
            let hot = vcol == c.warn() || vcol == c.crit();
            let live = match n {
                "cpu" => Live { level: Some(s.cpu as f32 / 100.0), ..Default::default() },
                "thermo" => Live { level: s.cpu_temp.map(temp_frac), fill: hot.then_some(vcol), badge: Some("cpu"), ..Default::default() },
                "battery" => battery_live(c),
                _ => Live::default(),
            };
            let sz = 18.0;
            icon3d(p, &look(c), n, l, cy - sz / 2.0, sz, acc, live)
        }
        Some("battery") => {
            let g = s.battery.map(|(pc, ch)| battery_glyph(pc, ch)).unwrap_or_default();
            draw_icon(p, c, t, &fo, &g, l, cy, acc)
        }
        Some(n) => draw_icon(p, c, t, &fo, classic_glyph(n), l, cy, acc),
        None => draw_icon(p, c, t, &fo, &icon, l, cy, acc),
    };
    p.text(title, &fo.fsm, l + iw + 6.0, cy, t.dim);
    p.text_r(&detail, &fo.fsm, r, cy, t.dim);
    let cy2 = y0 + 44.0;
    let bw = p.text(&big, &fo.big, l, cy2, vcol);
    if !unit.is_empty() {
        p.text(&unit, &fo.fsm, l + bw + 5.0, cy2 + 3.0, t.dim);
    }
}

/// Height of `usage_chart` (both of its charts take the same room).
const CHART_H: f32 = 96.0;

fn hour_name(h: i64) -> String {
    match h {
        0 => "12 AM".into(),
        12 => "12 PM".into(),
        h if h < 12 => format!("{h} AM"),
        h => format!("{} PM", h - 12),
    }
}

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WEEKDAYS_LONG: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// One bar chart with a Day / Week / Month switch shared by the AI cards: hour by hour
/// for the last 24 hours, or day by day for the last 7 or 30 days. Hover a bar for its numbers.
#[allow(clippy::too_many_arguments)]
fn usage_chart(
    p: &mut Painter,
    c: &Ctx,
    t: &Theme,
    l: f32,
    r: f32,
    y0: f32,
    avail: f32,
    id: &str,
    (hourly, daily, monthly): (&[f32], &[f32], &[f32]),
    fmt: &dyn Fn(f64) -> String,
    detail: &dyn Fn(u8, usize) -> String,
    acc: Color,
) -> f32 {
    let fs = c.cfg.popup.font_size;
    let fam = c.cfg.bar.font.as_str();
    let fsm = Font { family: fam, size: fs * 0.88, weight: 400 };
    let fhead = Font { family: fam, size: fs * 0.92, weight: 600 };
    let ftiny = Font { family: fam, size: fs * 0.78, weight: 400 };
    let off = local_offset_secs();
    let hover_at = |prefix: &str| -> Option<usize> { c.hover.as_deref().and_then(|h| h.strip_prefix(prefix)).and_then(|s| s.parse().ok()) };
    let centered = |p: &mut Painter, s: &str, f: &Font, cx: f32, cy: f32, col: Color| {
        let w = p.measure(s, f).0;
        p.text(s, f, (cx - w / 2.0).round(), cy, col);
    };
    let mut y = y0;
    let view = c.chart.min(2);
    // taller bars when the card has spare room (e.g. the other AI card is folded)
    let grow = (avail - CHART_H).clamp(0.0, 400.0);
    // the "Day | Week | Month" switch, in place of a title
    let cy = y + 8.0;
    let mut px = l;
    for (i, (key, label)) in [("chart:0", "Day"), ("chart:1", "Week"), ("chart:2", "Month")].into_iter().enumerate() {
        let on = view as usize == i;
        let f = if on { &fhead } else { &fsm };
        let tw = p.measure(label, f).0;
        let br = rect(px, cy - 10.0, px + tw + 16.0, cy + 10.0);
        if on {
            p.fill(br, 6.0, t.track);
        } else if hovered(c, key) {
            p.fill(br, 6.0, with_alpha(t.track, 0.5));
        }
        p.text(label, f, px + 8.0, cy, if on { t.text } else { t.dim });
        c.hits.borrow_mut().push((key.into(), [br.left, br.top, br.right, br.bottom]));
        px = br.right + 2.0;
    }

    // ---------------- hour by hour
    if view == 0 {
    let hp = format!("h:{id}:");
    let hov = hover_at(&hp).filter(|i| *i < hourly.len());
    let hour_now = c.now.div_euclid(3600);
    let n = hourly.len();
    let local_hour = |i: usize| ((hour_now - (n as i64 - 1 - i as i64)) * 3600 + off).div_euclid(3600).rem_euclid(24);
    let max = hourly.iter().cloned().fold(0.0f32, f32::max);
    match hov {
        Some(i) => {
            let when = format!("{} to {}:  ", hour_name(local_hour(i)), hour_name((local_hour(i) + 1) % 24));
            let w = p.text_r(&detail(0, i), &fsm, r, cy, t.text);
            p.text_r(&when, &fsm, r - w, cy, t.dim);
        }
        None if max > 0.0 => {
            p.text_r(&format!("busiest hour {}", fmt(max as f64)), &fsm, r, cy, t.dim);
        }
        None => {}
    }
    y += 22.0;
    let ch = 56.0 + grow;
    let gap = 2.0;
    let bw = ((r - l) - gap * (n as f32 - 1.0)) / n as f32;
    p.fill(rect(l, y + ch / 2.0, r, y + ch / 2.0 + 1.0), 0.0, with_alpha(t.faint, 0.6));
    if max <= 0.0 {
        centered(p, "No use in the last 24 hours", &fsm, (l + r) / 2.0, y + ch / 2.0 - 10.0, t.dim);
    }
    p.fill(rect(l, y + ch, r, y + ch + 1.0), 0.0, t.faint);
    for (i, v) in hourly.iter().enumerate() {
        let x = l + i as f32 * (bw + gap);
        let on = hov == Some(i);
        if on {
            p.fill(rect(x - 1.0, y - 2.0, x + bw + 1.0, y + ch), 3.0, t.track);
        }
        let hgt = if max > 0.0 && *v > 0.0 { (v / max * ch).max(2.0) } else { 0.0 };
        if hgt > 0.0 {
            let col = if hov.is_none() || on { acc } else { with_alpha(acc, 0.5) };
            p.fill(rect(x, y + ch - hgt, x + bw, y + ch), 2.0, col);
        }
        c.hits.borrow_mut().push((format!("{hp}{i}"), [x - gap / 2.0, y - 4.0, x + bw + gap / 2.0, y + ch + 16.0]));
    }
    y += ch + 4.0;
    for i in 0..n {
        let h = local_hour(i);
        if h % 6 == 0 && i + 4 < n {
            let x = l + i as f32 * (bw + gap);
            p.text(&hour_name(h), &ftiny, x, y + 6.0, t.dim);
        }
    }
    p.text_r("now", &ftiny, r, y + 6.0, t.dim);
    y += 14.0;
    return y - y0;
    }

    // ---------------- day by day: the last 7 days (week) or 30 days (month)
    let month = view == 2;
    let series = if month { monthly } else { daily };
    let dp = format!("{}:{id}:", if month { "m" } else { "d" });
    let nd = series.len();
    let hov = hover_at(&dp).filter(|i| *i < nd);
    let day_now = (c.now + off).div_euclid(86400);
    let day_of = |i: usize| day_now - (nd as i64 - 1 - i as i64);
    let weekday = |i: usize| (day_of(i) + 4).rem_euclid(7) as usize; // 1970-01-01 was a Thursday
    let date = |i: usize| {
        let (_, m, d) = civil(day_of(i));
        format!("{d} {}", MONTHS[(m - 1) as usize])
    };
    let day_name = |i: usize, long: bool| -> String {
        if i + 1 == nd {
            "Today".into()
        } else if i + 2 == nd && long {
            "Yesterday".into()
        } else if month {
            if long { format!("{} {}", WEEKDAYS[weekday(i)], date(i)) } else { date(i) }
        } else if long {
            WEEKDAYS_LONG[weekday(i)].into()
        } else {
            WEEKDAYS[weekday(i)].into()
        }
    };
    let maxd = series.iter().cloned().fold(0.0f32, f32::max);
    match hov {
        Some(i) => {
            let w = p.text_r(&detail(view, i), &fsm, r, cy, t.text);
            p.text_r(&format!("{}:  ", day_name(i, true)), &fsm, r - w, cy, t.dim);
        }
        None if maxd > 0.0 => {
            let sum: f32 = series.iter().sum();
            p.text_r(&format!("{nd} days {}", fmt(sum as f64)), &fsm, r, cy, t.dim);
        }
        None => {}
    }
    y += 22.0;
    let ch = 54.0 + grow;
    // a week has room for each day's number above its bar; a month does not
    let top_room = if month { 0.0 } else { 14.0 };
    let gap = if month { 3.0 } else { 8.0 };
    let bw = ((r - l) - gap * (nd as f32 - 1.0)) / nd as f32;
    p.fill(rect(l, y + ch, r, y + ch + 1.0), 0.0, t.faint);
    if maxd <= 0.0 {
        centered(p, &format!("No use in the last {nd} days"), &fsm, (l + r) / 2.0, y + ch / 2.0, t.dim);
    }
    for (i, v) in series.iter().enumerate() {
        let x = l + i as f32 * (bw + gap);
        let on = hov == Some(i);
        if on {
            p.fill(rect(x - gap / 2.0, y - 2.0, x + bw + gap / 2.0, y + ch), 3.0, t.track);
        }
        let hgt = if maxd > 0.0 && *v > 0.0 { (v / maxd * (ch - top_room)).max(2.0) } else { 0.0 };
        if hgt > 0.0 {
            let col = if hov.is_none() || on { acc } else { with_alpha(acc, 0.5) };
            p.fill(rect(x, y + ch - hgt, x + bw, y + ch), if month { 1.5 } else { 3.0 }, col);
            if !month {
                centered(p, &fmt(*v as f64), &ftiny, x + bw / 2.0, y + ch - hgt - 7.0, if on { t.text } else { t.dim });
            }
        }
        // a week names every day; a month marks every 7th day back from today
        if !month || (nd - 1 - i) % 7 == 0 {
            let label = day_name(i, false);
            let w = p.measure(&label, &ftiny).0;
            let cx = (x + bw / 2.0).clamp(l + w / 2.0, r - w / 2.0);
            centered(p, &label, &ftiny, cx, y + ch + 10.0, if i + 1 == nd { t.text } else { t.dim });
        }
        c.hits.borrow_mut().push((format!("{dp}{i}"), [x - gap / 2.0, y - 4.0, x + bw + gap / 2.0, y + ch + 18.0]));
    }
    y += ch + 20.0;
    y - y0
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// (year, month, day) of a day number counted from 1970-01-01.
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

/// "5 hours", "Weekly", ... from the limit's window length.
fn window_name(l: &Option<Limit>, fallback: &str) -> String {
    match l.as_ref().map(|l| l.window_min).unwrap_or(0) {
        0 => fallback.to_string(),
        10080 => "Weekly".into(),
        1440 => "Daily".into(),
        m if m % 60 == 0 => format!("{} hours", m / 60),
        m => format!("{m} min"),
    }
}

/// "1.2 GB" or "340 MB".
fn gb_or_mb(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1024.0 { format!("{:.1} GB", mb / 1024.0) } else { format!("{:.0} MB", mb) }
}
