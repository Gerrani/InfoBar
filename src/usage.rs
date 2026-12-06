//! Claude Code + Codex usage, read from their local log files.
//!
//! Runs on a low-priority background thread. Each file is read incrementally:
//! we remember the byte offset and only parse lines appended since last time,
//! so after the first scan a refresh costs almost nothing.

use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::io::{BufRead, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use crate::config::{Claude as ClaudeCfg, Codex as CodexCfg, Price};
use crate::util::{local_offset_secs, now_unix, parse_iso_utc};

/// History kept: a month (for the Month chart) and a day.
const KEEP_SECS: i64 = 31 * 86400;
const BLOCK: i64 = 5 * 3600;

#[derive(Clone, Default, Debug)]
pub struct ClaudeStats {
    pub found: bool,
    /// Current 5-hour block (Claude's usage window), if active.
    pub block_end: Option<i64>,
    pub block_start: Option<i64>,
    pub block_cost: f64,
    pub block_tokens: f64,
    pub block_in: f64,
    pub block_out: f64,
    pub block_cache_w: f64,
    pub block_cache_r: f64,
    pub block_msgs: u32,
    pub today_cost: f64,
    pub today_tokens: f64,
    pub week_cost: f64,
    pub week_tokens: f64,
    /// Cost per hour for the last 24 hours, oldest first (and tokens per hour).
    pub hourly: Vec<f32>,
    pub hourly_tokens: Vec<f32>,
    /// Cost and tokens per local day for the last 7 days, oldest first (last = today).
    pub daily: Vec<f32>,
    pub daily_tokens: Vec<f32>,
    /// Tokens per local day for the last 30 days, oldest first (last = today).
    pub monthly_tokens: Vec<f32>,
    pub month_tokens: f64,
    pub top_model: String,
    pub last_ts: i64,
    /// Plan limits (% used of the 5-hour and 7-day limits), as last saved by Claude Code.
    pub limit_5h: Option<Limit>,
    pub limit_7d: Option<Limit>,
    /// When Claude Code fetched those limits (unix seconds).
    pub limits_at: i64,
    /// When the live check last succeeded (0 = never), and why the last one failed.
    pub live_at: i64,
    pub live_note: String,
}

#[derive(Clone, Default, Debug)]
pub struct Limit {
    pub pct: f64,
    pub window_min: i64,
    pub resets_at: i64,
}

#[derive(Clone, Default, Debug)]
pub struct CodexStats {
    pub found: bool,
    pub primary: Option<Limit>,
    pub secondary: Option<Limit>,
    pub plan: String,
    pub today_tokens: f64,
    pub week_tokens: f64,
    pub hourly: Vec<f32>,
    /// Tokens per local day for the last 7 days, oldest first (last = today).
    pub daily: Vec<f32>,
    /// Tokens per local day for the last 30 days, oldest first (last = today).
    pub monthly: Vec<f32>,
    pub month_tokens: f64,
    pub last_ts: i64,
    /// When the live check last succeeded (0 = never), and why the last one failed.
    pub live_at: i64,
    pub live_note: String,
}

#[derive(Clone, Default, Debug)]
pub struct UsageData {
    pub claude: ClaudeStats,
    pub codex: CodexStats,
}

pub struct Shared {
    pub data: Mutex<UsageData>,
    pub cfg: Mutex<(ClaudeCfg, CodexCfg)>,
}

/// Start the background reader. `notify` is called after every refresh.
pub fn start(claude: ClaudeCfg, codex: CodexCfg, notify: impl Fn() + Send + 'static) -> (Arc<Shared>, std::thread::Thread) {
    let shared = Arc::new(Shared { data: Mutex::new(UsageData::default()), cfg: Mutex::new((claude, codex)) });
    let s2 = shared.clone();
    let h = std::thread::Builder::new()
        .name("usage".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            background_priority();
            let mut cl = ClaudeReader::default();
            let mut cx = CodexReader::default();
            let mut live = LiveAll::default();
            loop {
                let (ccfg, xcfg) = s2.cfg.lock().unwrap().clone();
                let mut d = UsageData::default();
                if ccfg.enabled {
                    d.claude = cl.refresh(&ccfg);
                }
                if xcfg.enabled {
                    d.codex = cx.refresh(&xcfg);
                }
                live.apply(&mut d, &ccfg, &xcfg);
                *s2.data.lock().unwrap() = d;
                notify();
                let mut secs = ccfg.refresh_seconds.min(xcfg.refresh_seconds);
                if ccfg.live {
                    secs = secs.min(ccfg.live_seconds.max(30));
                }
                if xcfg.live {
                    secs = secs.min(xcfg.live_seconds.max(30));
                }
                let secs = secs.max(5);
                std::thread::park_timeout(Duration::from_secs(secs as u64));
            }
        })
        .expect("spawn usage thread");
    (shared, h.thread().clone())
}

/// One synchronous scan (used by `--probe`).
pub fn probe(claude: &ClaudeCfg, codex: &CodexCfg) -> UsageData {
    let mut d = UsageData { claude: ClaudeReader::default().refresh(claude), codex: CodexReader::default().refresh(codex) };
    LiveAll::default().apply(&mut d, claude, codex);
    d
}

fn background_priority() {
    use windows::Win32::System::Threading::*;
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default()
}

fn walk_jsonl(dir: &Path, min_mtime: SystemTime, out: &mut Vec<(PathBuf, u64)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        let p = e.path();
        if ft.is_dir() {
            walk_jsonl(&p, min_mtime, out);
        } else if p.extension().is_some_and(|x| x == "jsonl") {
            if let Ok(m) = e.metadata() {
                if m.modified().map_or(false, |t| t >= min_mtime) {
                    out.push((p, m.len()));
                }
            }
        }
    }
}

/// Reads bytes appended to `path` since `offset`, calls `f` per complete line,
/// and returns the new offset.
fn read_new_lines(path: &Path, offset: u64, len: u64, buf: &mut Vec<u8>, mut f: impl FnMut(&str)) -> u64 {
    let start = if len < offset { 0 } else { offset }; // file was truncated/replaced
    if len == start {
        return start;
    }
    let Ok(mut file) = std::fs::File::open(path) else { return start };
    if file.seek(SeekFrom::Start(start)).is_err() {
        return start;
    }
    // Stream line by line through a small buffer: memory stays flat even when a
    // log has hundreds of MB of new data (first scan).
    let mut r = std::io::BufReader::with_capacity(64 * 1024, file.take(len - start));
    let mut pos = start;
    loop {
        buf.clear();
        match r.read_until(b'\n', buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if buf.last() != Some(&b'\n') {
                    break; // incomplete last line: read it again next time
                }
                pos += n as u64;
                if let Ok(s) = std::str::from_utf8(&buf[..n - 1]) {
                    f(s.trim_end_matches('\r'));
                }
            }
        }
    }
    pos
}

fn day_start(now: i64) -> i64 {
    let off = local_offset_secs();
    (now + off).div_euclid(86400) * 86400 - off
}

// ======================================================================= Claude

#[derive(Deserialize)]
struct CLine {
    timestamp: Option<String>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    message: Option<CMsg>,
}
#[derive(Deserialize)]
struct CMsg {
    id: Option<String>,
    model: Option<String>,
    usage: Option<CUsage>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct CUsage {
    input_tokens: u64,
    output_tokens: u64,
    cache_creation_input_tokens: u64,
    cache_read_input_tokens: u64,
    cache_creation: Option<CCache>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct CCache {
    ephemeral_5m_input_tokens: u64,
    ephemeral_1h_input_tokens: u64,
}

#[derive(Clone, Copy)]
struct CEntry {
    ts: i64,
    model: u16,
    inp: u32,
    out: u32,
    cw5: u32,
    cw1h: u32,
    cr: u32,
}

#[derive(Default)]
struct ClaudeReader {
    json_mtime: Option<SystemTime>,
    limits: (Option<Limit>, Option<Limit>, i64),
    offsets: HashMap<PathBuf, u64>,
    seen: HashSet<u64>,
    entries: Vec<CEntry>,
    models: Vec<String>,
    buf: Vec<u8>,
}

impl ClaudeReader {
    fn refresh(&mut self, cfg: &ClaudeCfg) -> ClaudeStats {
        let now = now_unix();
        let dir = cfg.dir.as_ref().map(PathBuf::from).unwrap_or_else(|| home().join(".claude"));
        let mut files = Vec::new();
        let min = SystemTime::now() - Duration::from_secs(KEEP_SECS as u64);
        walk_jsonl(&dir.join("projects"), min, &mut files);
        let found = dir.join("projects").is_dir();

        let mut buf = std::mem::take(&mut self.buf);
        for (path, len) in files {
            let off = self.offsets.get(&path).copied().unwrap_or(0);
            let new_off = read_new_lines(&path, off, len, &mut buf, |line| self.parse(line));
            self.offsets.insert(path, new_off);
        }
        buf.clear();
        buf.shrink_to(64 * 1024); // one long line can grow it; give that back
        self.buf = buf;

        // forget old data
        self.entries.retain(|e| e.ts >= now - KEEP_SECS);
        if self.seen.len() > 200_000 {
            self.seen.clear(); // offsets prevent re-reading, so this is safe
        }
        let mut st = self.aggregate(cfg, now);
        st.found = found;
        self.read_limits(now);
        let (last_ts, block_end) = (st.last_ts, st.block_end);
        let fix = |l: &Option<Limit>| l.clone().map(|mut l| {
            if l.resets_at > 0 && l.resets_at <= now {
                // That window has reset since Claude Code last checked.
                if last_ts > l.resets_at {
                    // Used since the reset: the real % is unknown until Claude Code checks again.
                    l.pct = f64::NAN;
                    let win = l.window_min * 60;
                    l.resets_at = match block_end {
                        Some(e) if l.window_min == 300 && e > now => e,
                        _ => l.resets_at + ((now - l.resets_at) / win + 1) * win,
                    };
                } else {
                    l.pct = 0.0;
                }
            }
            l
        });
        st.limit_5h = fix(&self.limits.0);
        st.limit_7d = fix(&self.limits.1);
        st.limits_at = self.limits.2;
        st
    }

    /// Claude Code keeps its last plan-usage reading in ~/.claude.json
    /// ("cachedUsageUtilization"). Read it only when that file changes. No network, no token.
    fn read_limits(&mut self, _now: i64) {
        let path = std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(|d| PathBuf::from(d).join(".claude.json"))
            .unwrap_or_else(|| home().join(".claude.json"));
        let m = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if m.is_none() || m == self.json_mtime {
            return;
        }
        self.json_mtime = m;
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { return };
        let c = &v["cachedUsageUtilization"];
        if !c.is_object() {
            return;
        }
        let u = &c["utilization"];
        let lim = |k: &str, window_min: i64| -> Option<Limit> {
            let o = &u[k];
            let pct = o["utilization_precise"].as_f64().or_else(|| o["utilization"].as_f64())?;
            let resets_at = o["resets_at"].as_str().and_then(parse_iso_utc).unwrap_or(0);
            Some(Limit { pct, window_min, resets_at })
        };
        let at = c["fetchedAtMs"].as_i64().unwrap_or(0) / 1000;
        self.limits = (lim("five_hour", 300), lim("seven_day", 10080), at);
    }

    fn parse(&mut self, line: &str) {
        if !line.contains("\"usage\"") || !line.contains("\"assistant\"") {
            return;
        }
        let Ok(l) = serde_json::from_str::<CLine>(line) else { return };
        let Some(m) = l.message else { return };
        let Some(u) = m.usage else { return };
        let Some(ts) = l.timestamp.as_deref().and_then(parse_iso_utc) else { return };
        let model = m.model.unwrap_or_default();
        if model.starts_with('<') {
            return; // "<synthetic>" messages are not billed
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        m.id.hash(&mut h);
        l.request_id.hash(&mut h);
        if (m.id.is_some() || l.request_id.is_some()) && !self.seen.insert(h.finish()) {
            return; // the same API response is logged once per content block
        }
        let mi = match self.models.iter().position(|x| *x == model) {
            Some(i) => i,
            None => {
                self.models.push(model);
                self.models.len() - 1
            }
        };
        let (cw5, cw1h) = match &u.cache_creation {
            Some(c) if c.ephemeral_5m_input_tokens + c.ephemeral_1h_input_tokens > 0 => {
                (c.ephemeral_5m_input_tokens, c.ephemeral_1h_input_tokens)
            }
            _ => (u.cache_creation_input_tokens, 0),
        };
        let c = |v: u64| v.min(u32::MAX as u64) as u32;
        self.entries.push(CEntry {
            ts,
            model: mi as u16,
            inp: c(u.input_tokens),
            out: c(u.output_tokens),
            cw5: c(cw5),
            cw1h: c(cw1h),
            cr: c(u.cache_read_input_tokens),
        });
    }

    fn aggregate(&mut self, cfg: &ClaudeCfg, now: i64) -> ClaudeStats {
        self.entries.sort_by_key(|e| e.ts);
        let prices: Vec<Option<&Price>> = self
            .models
            .iter()
            .map(|m| cfg.prices.iter().find(|p| !p.model.is_empty() && m.contains(&p.model)))
            .collect();
        let cost = |e: &CEntry| -> f64 {
            prices[e.model as usize].map_or(0.0, |p| {
                (e.inp as f64 * p.input
                    + e.out as f64 * p.output
                    + e.cw5 as f64 * p.cache_write_5m
                    + e.cw1h as f64 * p.cache_write_1h
                    + e.cr as f64 * p.cache_read)
                    / 1e6
            })
        };
        let toks = |e: &CEntry| (e.inp as u64 + e.out as u64 + e.cw5 as u64 + e.cw1h as u64 + e.cr as u64) as f64;

        let mut st = ClaudeStats {
            hourly: vec![0.0; 24],
            hourly_tokens: vec![0.0; 24],
            daily: vec![0.0; 7],
            daily_tokens: vec![0.0; 7],
            monthly_tokens: vec![0.0; 30],
            ..Default::default()
        };
        let today = day_start(now);
        let off = local_offset_secs();
        let day_now = (now + off).div_euclid(86400);
        let week = now - 7 * 86400;
        let hour_now = now.div_euclid(3600);

        // 5-hour blocks: a block starts at the hour of the first message after the
        // previous block ended, and lasts 5 hours.
        let (mut bstart, mut bend) = (i64::MIN, i64::MIN);
        let mut model_cost: HashMap<u16, f64> = HashMap::new();
        for e in &self.entries {
            if e.ts >= bend {
                bstart = e.ts.div_euclid(3600) * 3600;
                bend = bstart + BLOCK;
            }
            let (c, t) = (cost(e), toks(e));
            if e.ts >= week {
                st.week_cost += c;
                st.week_tokens += t;
            }
            if e.ts >= today {
                st.today_cost += c;
                st.today_tokens += t;
            }
            let age_h = hour_now - e.ts.div_euclid(3600);
            if (0..24).contains(&age_h) {
                st.hourly[23 - age_h as usize] += c as f32;
                st.hourly_tokens[23 - age_h as usize] += t as f32;
            }
            let age_d = day_now - (e.ts + off).div_euclid(86400);
            if (0..7).contains(&age_d) {
                st.daily[6 - age_d as usize] += c as f32;
                st.daily_tokens[6 - age_d as usize] += t as f32;
            }
            if (0..30).contains(&age_d) {
                st.monthly_tokens[29 - age_d as usize] += t as f32;
                st.month_tokens += t;
            }
            st.last_ts = st.last_ts.max(e.ts);
            if now < bend && e.ts >= bstart {
                st.block_cost += c;
                st.block_tokens += t;
                st.block_in += e.inp as f64;
                st.block_out += e.out as f64;
                st.block_cache_w += (e.cw5 + e.cw1h) as f64;
                st.block_cache_r += e.cr as f64;
                st.block_msgs += 1;
                *model_cost.entry(e.model).or_default() += c;
            }
        }
        if now < bend {
            st.block_start = Some(bstart);
            st.block_end = Some(bend);
        }
        if let Some((m, _)) = model_cost.iter().max_by(|a, b| a.1.total_cmp(b.1)) {
            st.top_model = self.models[*m as usize].trim_start_matches("claude-").to_string();
        }
        st
    }
}

// ======================================================================= Codex

#[derive(Default)]
struct CodexReader {
    offsets: HashMap<PathBuf, u64>,
    tokens: Vec<(i64, f64)>,
    latest: Option<(i64, Value)>,
    buf: Vec<u8>,
}

impl CodexReader {
    fn refresh(&mut self, cfg: &CodexCfg) -> CodexStats {
        let now = now_unix();
        let dir = cfg
            .dir
            .as_ref()
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("CODEX_HOME").map(PathBuf::from))
            .unwrap_or_else(|| home().join(".codex"));
        let sessions = dir.join("sessions");
        let mut files = Vec::new();
        walk_jsonl(&sessions, SystemTime::now() - Duration::from_secs(KEEP_SECS as u64), &mut files);

        let mut buf = std::mem::take(&mut self.buf);
        for (path, len) in files {
            let off = self.offsets.get(&path).copied().unwrap_or(0);
            let new_off = read_new_lines(&path, off, len, &mut buf, |line| self.parse(line));
            self.offsets.insert(path, new_off);
        }
        buf.clear();
        buf.shrink_to(64 * 1024);
        self.buf = buf;
        self.tokens.retain(|t| t.0 >= now - KEEP_SECS);

        let mut st = CodexStats { found: sessions.is_dir(), hourly: vec![0.0; 24], daily: vec![0.0; 7], monthly: vec![0.0; 30], ..Default::default() };
        let today = day_start(now);
        let off = local_offset_secs();
        let day_now = (now + off).div_euclid(86400);
        let hour_now = now.div_euclid(3600);
        for &(ts, t) in &self.tokens {
            if ts >= now - 7 * 86400 {
                st.week_tokens += t;
            }
            if ts >= today {
                st.today_tokens += t;
            }
            let age_h = hour_now - ts.div_euclid(3600);
            if (0..24).contains(&age_h) {
                st.hourly[23 - age_h as usize] += t as f32;
            }
            let age_d = day_now - (ts + off).div_euclid(86400);
            if (0..7).contains(&age_d) {
                st.daily[6 - age_d as usize] += t as f32;
            }
            if (0..30).contains(&age_d) {
                st.monthly[29 - age_d as usize] += t as f32;
                st.month_tokens += t;
            }
        }
        if let Some((ts, rl)) = &self.latest {
            st.last_ts = *ts;
            st.primary = limit(rl.get("primary"), *ts, now);
            st.secondary = limit(rl.get("secondary"), *ts, now);
            st.plan = rl.get("plan_type").and_then(|v| v.as_str()).unwrap_or("").to_string();
        }
        st
    }

    fn parse(&mut self, line: &str) {
        if !line.contains("\"token_count\"") {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { return };
        let Some(ts) = v.get("timestamp").and_then(|t| t.as_str()).and_then(parse_iso_utc) else { return };
        let p = &v["payload"];
        if p["type"] != "token_count" {
            return;
        }
        if let Some(t) = p["info"]["last_token_usage"]["total_tokens"].as_f64() {
            self.tokens.push((ts, t));
        }
        let rl = &p["rate_limits"];
        if rl.is_object() && self.latest.as_ref().is_none_or(|(lt, _)| ts >= *lt) {
            self.latest = Some((ts, rl.clone()));
        }
    }
}

fn limit(v: Option<&Value>, event_ts: i64, now: i64) -> Option<Limit> {
    let v = v?;
    let pct = v.get("used_percent")?.as_f64()?;
    let window_min = v.get("window_minutes").and_then(|x| x.as_i64()).unwrap_or(0);
    let resets_at = v
        .get("resets_at")
        .and_then(|x| x.as_i64())
        .or_else(|| v.get("resets_in_seconds").and_then(|x| x.as_i64()).map(|s| event_ts + s))
        .unwrap_or(0);
    // If the window already reset since the last Codex call, usage is back to 0.
    let pct = if resets_at > 0 && resets_at <= now { 0.0 } else { pct };
    Some(Limit { pct, window_min, resets_at })
}

// ---------------------------------------------------------------------------------------------
// Live plan limits, read from the same endpoints Claude Code (/usage) and Codex use themselves.
// The login token is read from the file the app saved on this PC and sent only to that app's
// own server. It is never written, logged or refreshed here.

/// One live source: when to ask next and the last good answer.
#[derive(Default)]
struct Live {
    next: i64,
    good: Option<(Option<Limit>, Option<Limit>, String)>,
    at: i64,
    note: String,
}

/// Failed check: message and seconds to wait before the next try.
type LiveErr = (String, i64);

impl Live {
    fn poll(&mut self, now: i64, every: u32, fetch: impl FnOnce() -> Result<(Option<Limit>, Option<Limit>, String), LiveErr>) {
        if now < self.next {
            return;
        }
        let every = every.max(30) as i64;
        match fetch() {
            Ok(v) => {
                self.good = Some(v);
                self.at = now;
                self.note.clear();
                self.next = now + every;
            }
            Err((msg, wait)) => {
                self.note = msg;
                self.next = now + wait.max(every);
            }
        }
    }

    /// The last good answer, if no more than 15 minutes old.
    fn fresh(&self, now: i64) -> Option<&(Option<Limit>, Option<Limit>, String)> {
        self.good.as_ref().filter(|_| now - self.at <= 900)
    }
}

fn http_err(status: u32, retry: Option<u64>, who: &str) -> LiveErr {
    match status {
        401 | 403 => (format!("login expired: open {who} to renew it"), 300),
        429 => ("busy (rate limited), trying again later".into(), retry.unwrap_or(300).min(3600) as i64),
        s => (format!("server error (HTTP {s})"), 120),
    }
}

fn claude_live(cfg: &ClaudeCfg, now: i64) -> Result<(Option<Limit>, Option<Limit>, String), LiveErr> {
    let dir = cfg.dir.as_ref().map(PathBuf::from).unwrap_or_else(|| home().join(".claude"));
    let text = std::fs::read_to_string(dir.join(".credentials.json")).map_err(|_| ("not logged in to Claude Code".to_string(), 300))?;
    let v: Value = serde_json::from_str(&text).map_err(|_| ("can't read Claude login file".to_string(), 300))?;
    let o = &v["claudeAiOauth"];
    let token = o["accessToken"].as_str().ok_or(("not logged in to Claude Code".to_string(), 300))?;
    if o["expiresAt"].as_i64().is_some_and(|e| e / 1000 <= now) {
        return Err(("login expired: open Claude Code to renew it".into(), 120));
    }
    let plan = o["subscriptionType"].as_str().unwrap_or("").to_string();
    let headers = [format!("Authorization: Bearer {token}"), "anthropic-beta: oauth-2025-04-20".into(), "Accept: application/json".into()];
    let r = crate::net::get("api.anthropic.com", "/api/oauth/usage", "claude-code/2.1.207", &headers).map_err(|e| (e, 60))?;
    if r.status != 200 {
        return Err(http_err(r.status, r.retry_after, "Claude Code"));
    }
    let j: Value = serde_json::from_str(&r.body).map_err(|_| ("unexpected reply".to_string(), 300))?;
    let lim = |k: &str, window_min: i64| -> Option<Limit> {
        let o = &j[k];
        let pct = o["utilization"].as_f64()?;
        let resets_at = o["resets_at"].as_str().and_then(parse_iso_utc).unwrap_or(0);
        Some(Limit { pct, window_min, resets_at })
    };
    let (a, b) = (lim("five_hour", 300), lim("seven_day", 10080));
    if a.is_none() && b.is_none() {
        return Err(("no limits in the reply".into(), 300));
    }
    Ok((a, b, plan))
}

fn codex_live(cfg: &CodexCfg, now: i64) -> Result<(Option<Limit>, Option<Limit>, String), LiveErr> {
    let dir = cfg
        .dir
        .as_ref()
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("CODEX_HOME").map(PathBuf::from))
        .unwrap_or_else(|| home().join(".codex"));
    let text = std::fs::read_to_string(dir.join("auth.json")).map_err(|_| ("not logged in to Codex".to_string(), 300))?;
    let v: Value = serde_json::from_str(&text).map_err(|_| ("can't read Codex login file".to_string(), 300))?;
    let t = &v["tokens"];
    let token = t["access_token"].as_str().ok_or(("Codex uses an API key, not a ChatGPT login".to_string(), 3600))?;
    let mut headers = vec![format!("Authorization: Bearer {token}"), "Accept: application/json".into()];
    if let Some(acc) = t["account_id"].as_str() {
        headers.push(format!("ChatGPT-Account-Id: {acc}"));
    }
    let r = crate::net::get("chatgpt.com", "/backend-api/wham/usage", "codex_cli_rs", &headers).map_err(|e| (e, 60))?;
    if r.status != 200 {
        return Err(http_err(r.status, r.retry_after, "Codex"));
    }
    let j: Value = serde_json::from_str(&r.body).map_err(|_| ("unexpected reply".to_string(), 300))?;
    let rl = &j["rate_limit"];
    let lim = |k: &str, default_min: i64| -> Option<Limit> {
        let w = &rl[k];
        let pct = w["used_percent"].as_f64()?;
        let window_min = w["limit_window_seconds"].as_i64().map_or(default_min, |s| s / 60);
        let resets_at = w["reset_at"]
            .as_i64()
            .or_else(|| w["reset_after_seconds"].as_i64().map(|s| now + s))
            .unwrap_or(0);
        Some(Limit { pct, window_min, resets_at })
    };
    let (a, b) = (lim("primary_window", 300), lim("secondary_window", 10080));
    if a.is_none() && b.is_none() {
        return Err(("no limits in the reply".into(), 300));
    }
    Ok((a, b, j["plan_type"].as_str().unwrap_or("").to_string()))
}

/// A window that has passed its reset time starts again at 0%.
fn roll(l: &Option<Limit>, now: i64) -> Option<Limit> {
    l.clone().map(|mut l| {
        if l.resets_at > 0 && l.resets_at <= now {
            l.pct = 0.0;
            let win = (l.window_min * 60).max(60);
            l.resets_at += ((now - l.resets_at) / win + 1) * win;
        }
        l
    })
}

/// Both live sources, kept by the usage thread.
#[derive(Default)]
struct LiveAll {
    claude: Live,
    codex: Live,
}

impl LiveAll {
    fn apply(&mut self, d: &mut UsageData, ccfg: &ClaudeCfg, xcfg: &CodexCfg) {
        let now = now_unix();
        if ccfg.enabled && ccfg.live {
            self.claude.poll(now, ccfg.live_seconds, || claude_live(ccfg, now));
            let c = &mut d.claude;
            if let Some((a, b, _)) = self.claude.fresh(now) {
                c.limit_5h = roll(a, now);
                c.limit_7d = roll(b, now);
                c.limits_at = self.claude.at;
                c.live_at = self.claude.at;
                // the real 5-hour window end beats the estimate from the logs
                if let (Some(l), Some(_)) = (&c.limit_5h, c.block_end) {
                    if l.resets_at > now {
                        c.block_end = Some(l.resets_at);
                    }
                }
            }
            c.live_note = self.claude.note.clone();
        }
        if xcfg.enabled && xcfg.live {
            self.codex.poll(now, xcfg.live_seconds, || codex_live(xcfg, now));
            let x = &mut d.codex;
            if let Some((a, b, plan)) = self.codex.fresh(now) {
                x.primary = roll(a, now);
                x.secondary = roll(b, now);
                if !plan.is_empty() {
                    x.plan = plan.clone();
                }
                x.live_at = self.codex.at;
                x.found = true;
            }
            x.live_note = self.codex.note.clone();
        }
    }
}
