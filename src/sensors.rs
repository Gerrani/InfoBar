//! Hardware sensors. Everything here is cheap: one PDH collect, a few
//! D3DKMT calls and two Win32 calls per refresh. No drivers, no admin, no WMI.

use std::ffi::c_void;
use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Foundation::LUID;
use windows::Win32::System::Performance::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::core::PCWSTR;

use crate::util::wide;

/// Double values, without clamping at 100 (PDH_FMT_NOCAP100).
const FMT: PDH_FMT = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000);

#[derive(Clone, Default, Debug)]
pub struct Snapshot {
    pub cpu: f64,
    pub cores: Vec<f64>,
    pub cpu_ghz: f64,
    pub cpu_temp: Option<f64>,
    pub gpu: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub ram_pct: f64,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub disk_busy: f64,
    pub disk_read: f64,
    pub disk_write: f64,
    pub net_down: f64,
    pub net_up: f64,
    pub battery: Option<(f64, bool)>,
    /// Battery voltage, and power in watts (positive = charging, negative = draining).
    pub bat_volts: Option<f64>,
    pub bat_watts: Option<f64>,
    /// Battery energy now / when full / when new (Wh), and charge cycles.
    pub bat_wh_now: Option<f64>,
    pub bat_wh_full: Option<f64>,
    pub bat_wh_design: Option<f64>,
    pub bat_cycles: Option<u32>,
    /// Windows' estimate of battery time left in seconds (on battery only).
    pub bat_left: Option<i64>,
    /// From the sensor helper (PawnIO): hottest core, motherboard chipset temperature,
    /// CPU package power and core voltage. `cpu_temp` is the CPU package temperature.
    pub cpu_temp_max: Option<f64>,
    pub board_temp: Option<f64>,
    pub cpu_watts: Option<f64>,
    pub cpu_volts: Option<f64>,
    /// Temperature of each CPU thread (from the sensor helper).
    pub core_temps: Vec<f32>,
    /// Drive C: free and total bytes; time since Windows started (seconds).
    pub disk_free: Option<(u64, u64)>,
    pub uptime: u64,
    /// Index into power::MODES.
    pub power: Option<usize>,
}

struct Gpu {
    handle: u32,
    luid: LUID,
    nodes: u32,
    last: Vec<i64>,
}

pub struct Sensors {
    query: PDH_HQUERY,
    /// Per-core counters live in their own query, read only while the popup is open.
    cores_query: PDH_HQUERY,
    c_cpu: PDH_HCOUNTER,
    c_cores: PDH_HCOUNTER,
    c_perf: PDH_HCOUNTER,
    c_freq: PDH_HCOUNTER,
    c_idle: PDH_HCOUNTER,
    c_dr: PDH_HCOUNTER,
    c_dw: PDH_HCOUNTER,
    net_ifs: Vec<u32>,
    net_ifs_at: std::time::Instant,
    net_last: Option<(u64, u64, std::time::Instant)>,
    gpus: Vec<Gpu>,
    last_gpu_t: std::time::Instant,
    buf: Vec<u8>,
    /// Battery driver handle; opened the first time it is needed (None inside = no battery).
    bat: Option<Option<crate::battery::Battery>>,
    /// Read battery voltage / watts on every sample (a bar item shows them).
    pub want_battery: bool,
    /// Readings shared by the sensor helper.
    helper: crate::sensorshm::Reader,
}

unsafe impl Send for Sensors {}

impl Sensors {
    pub fn new() -> Self {
        unsafe {
            let mut q = PDH_HQUERY::default();
            PdhOpenQueryW(PCWSTR::null(), 0, &mut q);
            let mut qc = PDH_HQUERY::default();
            PdhOpenQueryW(PCWSTR::null(), 0, &mut qc);
            let add_to = |q: PDH_HQUERY, path: &str| {
                let mut c = PDH_HCOUNTER::default();
                let w = wide(path);
                PdhAddEnglishCounterW(q, PCWSTR(w.as_ptr()), 0, &mut c);
                c
            };
            let add = |path: &str| add_to(q, path);
            let s = Self {
                query: q,
                cores_query: qc,
                c_cpu: add(r"\Processor Information(_Total)\% Processor Utility"),
                c_cores: add_to(qc, r"\Processor Information(*)\% Processor Utility"),
                c_perf: add(r"\Processor Information(_Total)\% Processor Performance"),
                c_freq: add(r"\Processor Information(_Total)\Processor Frequency"),
                c_idle: add(r"\PhysicalDisk(_Total)\% Idle Time"),
                c_dr: add(r"\PhysicalDisk(_Total)\Disk Read Bytes/sec"),
                c_dw: add(r"\PhysicalDisk(_Total)\Disk Write Bytes/sec"),
                net_ifs: hardware_interfaces(),
                net_ifs_at: std::time::Instant::now(),
                net_last: None,
                gpus: open_gpus(),
                last_gpu_t: std::time::Instant::now(),
                buf: Vec::new(),
                bat: None,
                want_battery: false,
                helper: Default::default(),
            };
            PdhCollectQueryData(q);
            PdhCollectQueryData(qc);
            s
        }
    }

    fn val(&self, c: PDH_HCOUNTER) -> f64 {
        unsafe {
            let mut v = PDH_FMT_COUNTERVALUE::default();
            if PdhGetFormattedCounterValue(c, FMT, None, &mut v) == 0 {
                v.Anonymous.doubleValue
            } else {
                0.0
            }
        }
    }

    /// Calls `f(instance_name, value)` for each instance of a wildcard counter.
    fn each(&mut self, c: PDH_HCOUNTER, mut f: impl FnMut(&[u16], f64)) {
        unsafe {
            let (mut size, mut count) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(c, FMT, &mut size, &mut count, None);
            if size == 0 {
                return;
            }
            if self.buf.len() < size as usize {
                self.buf.resize(size as usize, 0);
            }
            let items = self.buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(c, FMT, &mut size, &mut count, Some(items)) != 0 {
                return;
            }
            for i in 0..count as usize {
                let it = &*items.add(i);
                f(it.szName.as_wide(), it.FmtValue.Anonymous.doubleValue);
            }
        }
    }

    pub fn sample(&mut self, want_cores: bool) -> Snapshot {
        let mut s = Snapshot::default();
        unsafe { PdhCollectQueryData(self.query) };

        s.cpu = self.val(self.c_cpu).clamp(0.0, 100.0);
        s.cpu_ghz = self.val(self.c_perf) / 100.0 * self.val(self.c_freq) / 1000.0;
        s.disk_busy = (100.0 - self.val(self.c_idle)).clamp(0.0, 100.0);
        s.disk_read = self.val(self.c_dr);
        s.disk_write = self.val(self.c_dw);

        self.sample_net(&mut s);

        if want_cores {
            unsafe { PdhCollectQueryData(self.cores_query) };
            let mut cores: Vec<(u32, f64)> = Vec::new();
            self.each(self.c_cores, |name, v| {
                // instances are "0,3"; skip "_Total" and "0,_Total"
                let n = String::from_utf16_lossy(name);
                if let Some((_, idx)) = n.split_once(',') {
                    if let Ok(i) = idx.parse::<u32>() {
                        cores.push((i, v.clamp(0.0, 100.0)));
                    }
                }
            });
            cores.sort_by_key(|c| c.0);
            s.cores = cores.into_iter().map(|c| c.1).collect();
        }

        unsafe {
            let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if GlobalMemoryStatusEx(&mut m).is_ok() {
                let gb = 1024.0 * 1024.0 * 1024.0;
                s.ram_total_gb = m.ullTotalPhys as f64 / gb;
                s.ram_used_gb = (m.ullTotalPhys - m.ullAvailPhys) as f64 / gb;
                s.ram_pct = s.ram_used_gb / s.ram_total_gb * 100.0;
            }
            let mut p = SYSTEM_POWER_STATUS::default();
            if GetSystemPowerStatus(&mut p).is_ok() && p.BatteryFlag != 128 && p.BatteryLifePercent <= 100 {
                s.battery = Some((p.BatteryLifePercent as f64, p.ACLineStatus == 1));
                if p.ACLineStatus != 1 && p.BatteryLifeTime != u32::MAX && p.BatteryLifeTime > 0 {
                    s.bat_left = Some(p.BatteryLifeTime as i64);
                }
            }
        }
        // voltage / watts: only while the pop-up is open or a bar item needs them
        if s.battery.is_some() && (want_cores || self.want_battery) {
            let b = self.bat.get_or_insert_with(crate::battery::Battery::open);
            if let Some(b) = b {
                let r = b.read();
                s.bat_volts = r.volts;
                s.bat_watts = r.watts;
                s.bat_wh_now = r.wh_now;
                s.bat_wh_full = r.wh_full;
                s.bat_wh_design = r.wh_design;
                s.bat_cycles = r.cycles;
            }
        }

        self.sample_gpu(&mut s);
        if let Some(d) = self.helper.read() {
            let ok = |v: f32| (v.is_finite()).then_some(v as f64);
            s.cpu_temp = ok(d.cpu_pkg).or(ok(d.cpu_max));
            s.cpu_temp_max = ok(d.cpu_max);
            // older helpers left the chipset value undecoded: decode it here
            s.board_temp = ok(d.board).or_else(|| crate::sensorshm::pch_celsius(d.board_raw).map(|t| t as f64));
            s.cpu_watts = ok(d.cpu_watts);
            s.cpu_volts = ok(d.cpu_volts);
            s.core_temps = d.cores[..(d.n_cores as usize).min(d.cores.len())].iter().copied().filter(|v| v.is_finite()).collect();
        }
        // extra details for the pop-up's "All sensors" (only while it can be seen)
        if self.want_battery {
            unsafe {
                let (mut free, mut total) = (0u64, 0u64);
                let root: Vec<u16> = "C:\\".encode_utf16().chain(Some(0)).collect();
                if windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(windows::core::PCWSTR(root.as_ptr()), None, Some(&mut total), Some(&mut free)).is_ok() {
                    s.disk_free = Some((free, total));
                }
                s.uptime = windows::Win32::System::SystemInformation::GetTickCount64() / 1000;
            }
        }
        s
    }

    /// Network speed from interface byte counters. PDH's network counters cost ~2 ms
    /// per read; asking each real adapter directly costs a few microseconds.
    fn sample_net(&mut self, s: &mut Snapshot) {
        use windows::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
        let now = std::time::Instant::now();
        if now.duration_since(self.net_ifs_at).as_secs() >= 30 {
            self.net_ifs = hardware_interfaces(); // adapters come and go (VPN, USB, Wi-Fi)
            self.net_ifs_at = now;
        }
        let (mut rx, mut tx) = (0u64, 0u64);
        for &idx in &self.net_ifs {
            let mut row = MIB_IF_ROW2 { InterfaceIndex: idx, ..Default::default() };
            if unsafe { GetIfEntry2(&mut row) }.is_ok() {
                rx += row.InOctets;
                tx += row.OutOctets;
            }
        }
        if let Some((lrx, ltx, lt)) = self.net_last {
            let dt = now.duration_since(lt).as_secs_f64();
            if dt > 0.0 && rx >= lrx && tx >= ltx {
                s.net_down = (rx - lrx) as f64 / dt;
                s.net_up = (tx - ltx) as f64 / dt;
            }
        }
        self.net_last = Some((rx, tx, now));
    }

    /// GPU load the same way Task Manager does it: busiest engine's running time / wall time.
    fn sample_gpu(&mut self, s: &mut Snapshot) {
        let now = std::time::Instant::now();
        let wall = now.duration_since(self.last_gpu_t).as_nanos() as f64 / 100.0; // 100ns units
        self.last_gpu_t = now;
        let mut best: Option<f64> = None;
        let mut temp: Option<f64> = None;
        for g in &mut self.gpus {
            for n in 0..g.nodes as usize {
                let rt = node_running_time(g.luid, n as u32);
                let prev = g.last[n];
                g.last[n] = rt;
                if prev > 0 && rt >= prev && wall > 0.0 {
                    let u = ((rt - prev) as f64 / wall * 100.0).clamp(0.0, 100.0);
                    best = Some(best.map_or(u, |b: f64| b.max(u)));
                }
            }
            if let Some(t) = adapter_temp(g.handle) {
                temp = Some(temp.map_or(t, |x: f64| x.max(t)));
            }
        }
        s.gpu = best;
        s.gpu_temp = temp;
    }
}

/// Indexes of physical network adapters (no loopback, no filter/virtual layers).
fn hardware_interfaces() -> Vec<u32> {
    use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
    unsafe {
        let mut t: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut t).is_err() || t.is_null() {
            return vec![];
        }
        let n = (*t).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), n);
        let list = rows
            .iter()
            .filter(|r| {
                let f = r.InterfaceAndOperStatusFlags._bitfield;
                let hardware = f & 1 != 0;
                let filter = f & 2 != 0;
                hardware && !filter && r.Type != 24
            })
            .map(|r| r.InterfaceIndex)
            .collect();
        FreeMibTable(t as *const _);
        list
    }
}

fn open_gpus() -> Vec<Gpu> {
    unsafe {
        let mut e = D3DKMT_ENUMADAPTERS2::default();
        if D3DKMTEnumAdapters2(&mut e).is_err() || e.NumAdapters == 0 {
            return vec![];
        }
        let mut list = vec![D3DKMT_ADAPTERINFO::default(); e.NumAdapters as usize];
        e.pAdapters = list.as_mut_ptr();
        if D3DKMTEnumAdapters2(&mut e).is_err() {
            return vec![];
        }
        list.truncate(e.NumAdapters as usize);
        list.iter()
            .filter_map(|a| {
                let mut q = D3DKMT_QUERYSTATISTICS {
                    Type: D3DKMT_QUERYSTATISTICS_ADAPTER,
                    AdapterLuid: a.AdapterLuid,
                    ..Default::default()
                };
                // The API writes the result through this pointer, so pass it as *mut.
                if D3DKMTQueryStatistics(&mut q as *mut _ as *const _).is_err() {
                    return None;
                }
                let nodes = q.QueryResult.AdapterInformation.NodeCount;
                // Skip the "Microsoft Basic Render Driver" (software adapter has no sources and few nodes)
                if nodes == 0 {
                    return None;
                }
                Some(Gpu { handle: a.hAdapter, luid: a.AdapterLuid, nodes, last: vec![0; nodes as usize] })
            })
            .collect()
    }
}

fn node_running_time(luid: LUID, node: u32) -> i64 {
    unsafe {
        let mut q = D3DKMT_QUERYSTATISTICS {
            Type: D3DKMT_QUERYSTATISTICS_NODE,
            AdapterLuid: luid,
            ..Default::default()
        };
        q.Anonymous.QueryNode.NodeId = node;
        if D3DKMTQueryStatistics(&mut q as *mut _ as *const _).is_err() {
            return 0;
        }
        q.QueryResult.NodeInformation.GlobalInformation.RunningTime
    }
}

fn adapter_temp(handle: u32) -> Option<f64> {
    unsafe {
        let mut perf = D3DKMT_ADAPTER_PERFDATA::default();
        let mut q = D3DKMT_QUERYADAPTERINFO {
            hAdapter: handle,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: &mut perf as *mut _ as *mut c_void,
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
        };
        if D3DKMTQueryAdapterInfo(&mut q).is_err() || perf.Temperature == 0 {
            return None;
        }
        Some(perf.Temperature as f64 / 10.0) // deci-Celsius
    }
}

/// Debug: time each PDH counter on its own (`--probe --timing`).
pub fn timing() {
    let paths = [
        r"\Processor Information(_Total)\% Processor Utility",
        r"\Processor Information(*)\% Processor Utility",
        r"\Processor Information(_Total)\% Processor Performance",
        r"\Processor Information(_Total)\Processor Frequency",
        r"\Processor(_Total)\% Processor Time",
        r"\PhysicalDisk(_Total)\% Idle Time",
        r"\PhysicalDisk(_Total)\Disk Read Bytes/sec",
    ];
    for path in paths {
        unsafe {
            let mut q = PDH_HQUERY::default();
            PdhOpenQueryW(PCWSTR::null(), 0, &mut q);
            let mut c = PDH_HCOUNTER::default();
            let w = wide(path);
            PdhAddEnglishCounterW(q, PCWSTR(w.as_ptr()), 0, &mut c);
            PdhCollectQueryData(q);
            std::thread::sleep(std::time::Duration::from_millis(300));
            let t = std::time::Instant::now();
            for _ in 0..20 {
                PdhCollectQueryData(q);
            }
            println!("{:>8.3} ms  {path}", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
            PdhCloseQuery(q);
        }
    }
    let mut s = Sensors::new();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let t = std::time::Instant::now();
    for _ in 0..20 {
        s.sample_gpu(&mut Snapshot::default());
    }
    println!("{:>8.3} ms  GPU via D3DKMT", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
    let t = std::time::Instant::now();
    for _ in 0..20 {
        s.sample(false);
    }
    println!("{:>8.3} ms  full sample", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
}
