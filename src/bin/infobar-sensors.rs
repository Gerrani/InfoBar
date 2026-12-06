//! InfoBar sensor helper.
//!
//! Reads real hardware temperatures that Windows itself does not report:
//!   - CPU package and per-core temperature, CPU power and core voltage (Intel MSRs)
//!   - chipset (PCH) temperature on the motherboard
//! through the signed PawnIO driver and its official signed modules. This needs admin
//! rights, so it runs as its own tiny process (started at login by Task Scheduler) and
//! shares the numbers with InfoBar through a read-only block of memory. It only ever
//! reads; it never writes to the hardware.

#![windows_subsystem = "windows"]

#[path = "../sensorshm.rs"]
mod sensorshm;

use sensorshm::{Data, MAX_CORES, wide};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;
use windows::core::PCWSTR;

const INTEL_MSR: &[u8] = include_bytes!("../../res/pawnio/IntelMSR.bin");
const INTEL_PCH: &[u8] = include_bytes!("../../res/pawnio/IntelPCHThermal.bin");

const IOCTL_LOAD: u32 = (41_394 << 16) | (0x821 << 2);
const IOCTL_EXEC: u32 = (41_394 << 16) | (0x841 << 2);

const MSR_PERF_STATUS: u64 = 0x198;
const MSR_THERM_STATUS: u64 = 0x19C;
const MSR_TEMPERATURE_TARGET: u64 = 0x1A2;
const MSR_PACKAGE_THERM_STATUS: u64 = 0x1B1;
const MSR_RAPL_POWER_UNIT: u64 = 0x606;
const MSR_PKG_ENERGY_STATUS: u64 = 0x611;

/// One PawnIO handle with one module loaded.
struct Module(HANDLE);

impl Module {
    fn load(blob: &[u8]) -> Option<Module> {
        let path = wide(r"\\?\GLOBALROOT\Device\PawnIO");
        unsafe {
            let h = CreateFileW(
                PCWSTR(path.as_ptr()),
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
            .ok()?;
            let m = Module(h);
            let mut ret = 0u32;
            DeviceIoControl(h, IOCTL_LOAD, Some(blob.as_ptr() as _), blob.len() as u32, None, 0, Some(&mut ret), None).ok()?;
            Some(m)
        }
    }

    /// Run a module function: `input` and the result are arrays of 64-bit values.
    fn exec(&self, name: &str, input: &[u64], out_n: usize) -> Option<Vec<u64>> {
        let mut buf = vec![0u8; 32 + input.len() * 8];
        let nb = name.as_bytes();
        buf[..nb.len().min(31)].copy_from_slice(&nb[..nb.len().min(31)]);
        for (i, v) in input.iter().enumerate() {
            buf[32 + i * 8..40 + i * 8].copy_from_slice(&v.to_le_bytes());
        }
        let mut out = vec![0u8; out_n * 8];
        let mut ret = 0u32;
        unsafe {
            DeviceIoControl(
                self.0,
                IOCTL_EXEC,
                Some(buf.as_ptr() as _),
                buf.len() as u32,
                if out_n > 0 { Some(out.as_mut_ptr() as _) } else { None },
                out.len() as u32,
                Some(&mut ret),
                None,
            )
            .ok()?;
        }
        Some(out.chunks_exact(8).take(ret as usize / 8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect())
    }

    fn msr(&self, index: u64) -> Option<u64> {
        self.exec("ioctl_read_msr", &[index], 1)?.first().copied()
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// The shared memory block InfoBar reads. Readable by the signed-in user, writable only here.
struct Shared(*mut Data);

impl Shared {
    fn create() -> Option<Shared> {
        // SYSTEM and Administrators: full access. Interactive users: read only.
        let sddl = wide("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GR;;;IU)");
        let name = wide(sensorshm::NAME);
        unsafe {
            let mut psd = PSECURITY_DESCRIPTOR::default();
            ConvertStringSecurityDescriptorToSecurityDescriptorW(PCWSTR(sddl.as_ptr()), SDDL_REVISION_1, &mut psd, None).ok()?;
            let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: psd.0, bInheritHandle: false.into() };
            let h = CreateFileMappingW(INVALID_HANDLE_VALUE, Some(&sa), PAGE_READWRITE, 0, size_of::<Data>() as u32, PCWSTR(name.as_ptr())).ok()?;
            let v = MapViewOfFile(h, FILE_MAP_ALL_ACCESS, 0, 0, size_of::<Data>());
            if v.Value.is_null() {
                return None;
            }
            // the mapping handle stays open for the life of the process
            let p = v.Value as *mut Data;
            std::ptr::write_volatile(p, Data::default());
            Some(Shared(p))
        }
    }

    fn publish(&self, d: &Data) {
        unsafe {
            let p = self.0;
            let seq = std::ptr::read_volatile(&(*p).seq);
            std::ptr::write_volatile(&mut (*p).seq, seq.wrapping_add(1) | 1); // odd: writing
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            let mut copy = *d;
            copy.seq = seq.wrapping_add(1) | 1;
            std::ptr::write_volatile(p, copy);
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            std::ptr::write_volatile(&mut (*p).seq, (seq | 1).wrapping_add(1)); // even: done
        }
    }
}

fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn main() {
    // only one helper at a time
    let mutex_name = wide("Local\\InfoBarSensors.Single");
    let _m = unsafe { CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return;
    }
    let Some(shared) = Shared::create() else { return };
    let msr = Module::load(INTEL_MSR);
    let pch = Module::load(INTEL_PCH);
    if msr.is_none() && pch.is_none() {
        return; // PawnIO is not installed (or this is not an Intel PC)
    }

    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get()).min(MAX_CORES).min(64);
    let tjmax = msr
        .as_ref()
        .and_then(|m| m.msr(MSR_TEMPERATURE_TARGET))
        .map(|v| ((v >> 16) & 0xFF) as f32)
        .filter(|t| *t >= 60.0 && *t <= 130.0)
        .unwrap_or(100.0);
    let energy_unit = msr.as_ref().and_then(|m| m.msr(MSR_RAPL_POWER_UNIT)).map(|v| 1.0 / (1u64 << ((v >> 8) & 0x1F)) as f64);
    let mut last_energy: Option<(u32, std::time::Instant)> = None;
    let thread = unsafe { GetCurrentThread() };
    let all = if cpus >= 64 { usize::MAX } else { (1usize << cpus) - 1 };

    loop {
        let mut d = Data::default();
        d.time = now_unix();
        if let Some(m) = &msr {
            // per-core temperature: each core reports its own, so run on each one in turn
            let mut max = f32::NAN;
            for i in 0..cpus {
                unsafe {
                    SetThreadAffinityMask(thread, 1usize << i);
                }
                if let Some(v) = m.msr(MSR_THERM_STATUS) {
                    if v & (1 << 31) != 0 {
                        let t = tjmax - ((v >> 16) & 0x7F) as f32;
                        d.cores[i] = t;
                        max = if max.is_nan() { t } else { max.max(t) };
                    }
                }
                if i == 0 {
                    // core voltage (VID), in 1/8192 V
                    if let Some(v) = m.msr(MSR_PERF_STATUS) {
                        let volts = ((v >> 32) & 0xFFFF) as f32 / 8192.0;
                        if volts > 0.2 && volts < 2.0 {
                            d.cpu_volts = volts;
                        }
                    }
                }
            }
            unsafe {
                SetThreadAffinityMask(thread, all);
            }
            d.n_cores = cpus as u32;
            d.cpu_max = max;
            if let Some(v) = m.msr(MSR_PACKAGE_THERM_STATUS) {
                d.cpu_pkg = tjmax - ((v >> 16) & 0x7F) as f32;
            }
            // package power from the energy counter
            if let (Some(unit), Some(v)) = (energy_unit, m.msr(MSR_PKG_ENERGY_STATUS)) {
                let e = v as u32;
                let now = std::time::Instant::now();
                if let Some((pe, pt)) = last_energy {
                    let dt = now.duration_since(pt).as_secs_f64();
                    if dt > 0.2 {
                        d.cpu_watts = (e.wrapping_sub(pe) as f64 * unit / dt) as f32;
                    }
                }
                last_energy = Some((e, now));
            }
        }
        if let Some(p) = &pch {
            if let Some(o) = p.exec("ioctl_read_raw", &[], 2) {
                if o.len() == 2 {
                    let (raw, route) = (o[0] as u32, o[1]);
                    d.board_raw = raw;
                    d.board = match route {
                        // PCH thermal device: 0.5 °C steps, -50 °C offset
                        1 => (raw & 0x1FF) as f32 / 2.0 - 50.0,
                        // PWRM window (TSS0): valid bit + 9-bit whole °C
                        2 => sensorshm::pch_celsius(raw).unwrap_or(f32::NAN),
                        _ => f32::NAN,
                    };
                    if !(5.0..=125.0).contains(&d.board) {
                        d.board = f32::NAN;
                    }
                }
            }
        }
        shared.publish(&d);
        std::thread::sleep(std::time::Duration::from_millis(1000));
    }
}
