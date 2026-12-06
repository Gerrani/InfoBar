//! The small block of shared memory between the sensor helper (which runs with admin
//! rights, because reading CPU temperatures needs the PawnIO driver) and InfoBar
//! (which runs as a normal app and only reads it).

#![allow(dead_code)]

/// Name of the shared memory block (per Windows session).
pub const NAME: &str = "Local\\InfoBarSensors.v1";
pub const MAGIC: u32 = 0x4942_5331; // "IBS1"
pub const MAX_CORES: usize = 32;

/// Values are NaN when unknown.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Data {
    pub magic: u32,
    /// Odd while the helper is writing.
    pub seq: u32,
    /// Unix time of the last update.
    pub time: i64,
    /// CPU package temperature, °C.
    pub cpu_pkg: f32,
    /// Hottest core, °C.
    pub cpu_max: f32,
    /// Chipset (PCH) temperature on the motherboard, °C.
    pub board: f32,
    /// CPU package power, watts.
    pub cpu_watts: f32,
    /// CPU core voltage, volts.
    pub cpu_volts: f32,
    /// Raw PCH register, for diagnostics.
    pub board_raw: u32,
    pub n_cores: u32,
    pub cores: [f32; MAX_CORES],
}

impl Default for Data {
    fn default() -> Self {
        Data {
            magic: MAGIC,
            seq: 0,
            time: 0,
            cpu_pkg: f32::NAN,
            cpu_max: f32::NAN,
            board: f32::NAN,
            cpu_watts: f32::NAN,
            cpu_volts: f32::NAN,
            board_raw: 0,
            n_cores: 0,
            cores: [f32::NAN; MAX_CORES],
        }
    }
}

/// Chipset temperature from the raw PCH register (TSS0 at PWRMBASE + 0x1560):
/// a 9-bit signed whole-degree value, with a valid bit (bit 9, or bit 31 on some chips).
pub fn pch_celsius(raw: u32) -> Option<f32> {
    if raw & 0x200 == 0 && raw & 0x8000_0000 == 0 {
        return None;
    }
    let v = (raw & 0x1FF) as i32;
    let t = if v & 0x100 != 0 { v - 0x200 } else { v } as f32;
    (5.0..=125.0).contains(&t).then_some(t)
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Read side (InfoBar). Opens the block lazily and copies a consistent snapshot.
pub struct Reader {
    view: Option<*const Data>,
    last_try: Option<std::time::Instant>,
}

impl Default for Reader {
    fn default() -> Self {
        Reader { view: None, last_try: None }
    }
}

impl Reader {
    /// The latest readings, or None if the helper is not running (or stopped updating).
    pub fn read(&mut self) -> Option<Data> {
        use windows::Win32::System::Memory::*;
        use windows::core::PCWSTR;
        if self.view.is_none() {
            // try to connect at most every 5 s
            if self.last_try.is_some_and(|t| t.elapsed().as_secs() < 5) {
                return None;
            }
            self.last_try = Some(std::time::Instant::now());
            let n = wide(NAME);
            unsafe {
                let h = OpenFileMappingW(FILE_MAP_READ.0, false, PCWSTR(n.as_ptr())).ok()?;
                let v = MapViewOfFile(h, FILE_MAP_READ, 0, 0, size_of::<Data>());
                let _ = windows::Win32::Foundation::CloseHandle(h); // the view keeps it alive
                if v.Value.is_null() {
                    return None;
                }
                self.view = Some(v.Value as *const Data);
            }
        }
        let p = self.view?;
        for _ in 0..4 {
            unsafe {
                let s1 = std::ptr::read_volatile(&(*p).seq);
                if s1 & 1 == 1 {
                    std::thread::yield_now();
                    continue;
                }
                let d = std::ptr::read_volatile(p);
                let s2 = std::ptr::read_volatile(&(*p).seq);
                if s1 == s2 && d.magic == MAGIC {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
                    // stale data (helper stopped): treat as not running
                    return (now - d.time < 10).then_some(d);
                }
            }
        }
        None
    }
}
