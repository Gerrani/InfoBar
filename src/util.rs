//! Small helpers: wide strings, colors, time and number formatting.

use std::collections::VecDeque;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Parse "#RRGGBB" or "#RRGGBBAA". Returns None for anything else (e.g. "auto").
pub fn parse_color(s: &str) -> Option<D2D1_COLOR_F> {
    let h = s.trim().strip_prefix('#')?;
    let v = u32::from_str_radix(h, 16).ok()?;
    let (r, g, b, a) = match h.len() {
        6 => (v >> 16 & 255, v >> 8 & 255, v & 255, 255),
        8 => (v >> 24 & 255, v >> 16 & 255, v >> 8 & 255, v & 255),
        _ => return None,
    };
    Some(rgba(r as u8, g as u8, b as u8, a as f32 / 255.0))
}

pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a }
}

pub fn with_alpha(c: D2D1_COLOR_F, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { a: c.a * a, ..c }
}

// ---------------------------------------------------------------- time

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Seconds to add to UTC to get local time (includes DST).
pub fn local_offset_secs() -> i64 {
    use windows::Win32::System::Time::*;
    unsafe {
        let mut tz = TIME_ZONE_INFORMATION::default();
        let r = GetTimeZoneInformation(&mut tz);
        let mut bias = tz.Bias;
        if r == 2 {
            bias += tz.DaylightBias; // TIME_ZONE_ID_DAYLIGHT
        } else {
            bias += tz.StandardBias;
        }
        -(bias as i64) * 60
    }
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Parse "2026-12-05T17:07:00.927Z" (UTC) into unix seconds.
pub fn parse_iso_utc(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, mi, se) = (n(11..13)?, n(14..16)?, n(17..19)?);
    Some(days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + se)
}

// ---------------------------------------------------------------- formatting

pub fn fmt_rate(bps: f64) -> String {
    let (v, u) = if bps >= 1e9 {
        (bps / 1e9, "G")
    } else if bps >= 1e6 {
        (bps / 1e6, "M")
    } else if bps >= 1e3 {
        (bps / 1e3, "K")
    } else {
        (bps, "B")
    };
    if u == "B" {
        format!("{:.0}B/s", v)
    } else if v >= 100.0 {
        format!("{:.0}{u}/s", v)
    } else {
        format!("{:.1}{u}/s", v)
    }
}

pub fn fmt_tokens(t: f64) -> String {
    if t >= 1e9 {
        format!("{:.2}B", t / 1e9)
    } else if t >= 1e6 {
        format!("{:.1}M", t / 1e6)
    } else if t >= 1e3 {
        format!("{:.1}K", t / 1e3)
    } else {
        format!("{:.0}", t)
    }
}

pub fn fmt_money(v: f64) -> String {
    if v >= 1000.0 {
        format!("${:.0}", v)
    } else if v >= 100.0 {
        format!("${:.1}", v)
    } else {
        format!("${:.2}", v)
    }
}

/// "2h 13m", "45m", "3d 4h"
pub fn fmt_dur(secs: i64) -> String {
    let s = secs.max(0);
    let (d, h, m) = (s / 86400, s % 86400 / 3600, s % 3600 / 60);
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

// ---------------------------------------------------------------- history ring

#[derive(Clone)]
pub struct Ring {
    pub buf: VecDeque<f32>,
    cap: usize,
}

impl Ring {
    pub fn new(cap: usize) -> Self {
        Self { buf: VecDeque::with_capacity(cap), cap: cap.max(2) }
    }
    pub fn push(&mut self, v: f32) {
        if self.buf.len() == self.cap {
            self.buf.pop_front();
        }
        self.buf.push_back(v);
    }
    pub fn set_cap(&mut self, cap: usize) {
        self.cap = cap.max(2);
        while self.buf.len() > self.cap {
            self.buf.pop_front();
        }
    }
    pub fn max(&self) -> f32 {
        self.buf.iter().copied().fold(0.0, f32::max)
    }
}
