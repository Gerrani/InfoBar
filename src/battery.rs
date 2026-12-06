//! Battery voltage and charge / discharge rate, read straight from the battery driver.
//! No admin rights needed. CPU voltage is not readable without a kernel driver, so it isn't here.

use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Power::*;
use windows::core::PCWSTR;

pub struct Battery {
    h: HANDLE,
    tag: u32,
}

/// Volts, and watts (positive = charging, negative = draining).
#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    pub volts: Option<f64>,
    pub watts: Option<f64>,
    /// Energy stored now, when full, and when new (watt-hours), and charge cycles so far.
    pub wh_now: Option<f64>,
    pub wh_full: Option<f64>,
    pub wh_design: Option<f64>,
    pub cycles: Option<u32>,
}

impl Battery {
    /// Opens the first battery, if the PC has one.
    pub fn open() -> Option<Self> {
        unsafe {
            let set = SetupDiGetClassDevsW(Some(&GUID_DEVICE_BATTERY), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE).ok()?;
            let path = device_path(set);
            let _ = SetupDiDestroyDeviceInfoList(set);
            let path = path?;
            let h = CreateFileW(
                PCWSTR(path.as_ptr()),
                0xC000_0000, // GENERIC_READ | GENERIC_WRITE
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
            .ok()?;
            let mut b = Battery { h, tag: 0 };
            if !b.query_tag() {
                return None;
            }
            Some(b)
        }
    }

    fn query_tag(&mut self) -> bool {
        unsafe {
            let wait: u32 = 0;
            let mut tag: u32 = 0;
            let mut got = 0u32;
            let ok = DeviceIoControl(
                self.h,
                IOCTL_BATTERY_QUERY_TAG,
                Some(&wait as *const u32 as *const _),
                4,
                Some(&mut tag as *mut u32 as *mut _),
                4,
                Some(&mut got),
                None,
            )
            .is_ok();
            self.tag = tag;
            ok && tag != BATTERY_TAG_INVALID
        }
    }

    pub fn read(&mut self) -> Reading {
        for _ in 0..2 {
            if let Some(mut r) = self.status() {
                if let Some(i) = self.info() {
                    let wh = |v: u32| (v > 0 && v != BATTERY_UNKNOWN_CAPACITY).then(|| v as f64 / 1000.0);
                    r.wh_full = wh(i.FullChargedCapacity);
                    r.wh_design = wh(i.DesignedCapacity);
                    r.cycles = (i.CycleCount > 0).then_some(i.CycleCount);
                }
                return r;
            }
            // the battery tag changes when a battery is removed / re-inserted
            if !self.query_tag() {
                break;
            }
        }
        Reading::default()
    }

    fn status(&self) -> Option<Reading> {
        unsafe {
            let ws = BATTERY_WAIT_STATUS { BatteryTag: self.tag, ..Default::default() };
            let mut bs = BATTERY_STATUS::default();
            let mut got = 0u32;
            DeviceIoControl(
                self.h,
                IOCTL_BATTERY_QUERY_STATUS,
                Some(&ws as *const _ as *const _),
                size_of::<BATTERY_WAIT_STATUS>() as u32,
                Some(&mut bs as *mut _ as *mut _),
                size_of::<BATTERY_STATUS>() as u32,
                Some(&mut got),
                None,
            )
            .ok()?;
            let volts = (bs.Voltage != BATTERY_UNKNOWN_VOLTAGE && bs.Voltage > 0).then(|| bs.Voltage as f64 / 1000.0);
            let watts = (bs.Rate != BATTERY_UNKNOWN_RATE as i32).then(|| bs.Rate as f64 / 1000.0);
            let wh_now = (bs.Capacity != BATTERY_UNKNOWN_CAPACITY).then(|| bs.Capacity as f64 / 1000.0);
            Some(Reading { volts, watts, wh_now, ..Default::default() })
        }
    }

    /// Capacity when full / when new, and charge cycles.
    fn info(&self) -> Option<BATTERY_INFORMATION> {
        unsafe {
            let q = BATTERY_QUERY_INFORMATION { BatteryTag: self.tag, InformationLevel: BatteryInformation, AtRate: 0 };
            let mut bi = BATTERY_INFORMATION::default();
            let mut got = 0u32;
            DeviceIoControl(
                self.h,
                IOCTL_BATTERY_QUERY_INFORMATION,
                Some(&q as *const _ as *const _),
                size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                Some(&mut bi as *mut _ as *mut _),
                size_of::<BATTERY_INFORMATION>() as u32,
                Some(&mut got),
                None,
            )
            .ok()?;
            Some(bi)
        }
    }
}

impl Drop for Battery {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.h);
        }
    }
}

unsafe fn device_path(set: HDEVINFO) -> Option<Vec<u16>> {
    unsafe {
        let mut did = SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
        SetupDiEnumDeviceInterfaces(set, None, &GUID_DEVICE_BATTERY, 0, &mut did).ok()?;
        let mut need = 0u32;
        let _ = SetupDiGetDeviceInterfaceDetailW(set, &did, None, 0, Some(&mut need), None);
        if need < 8 {
            return None;
        }
        // u32 storage keeps the struct properly aligned
        let mut buf = vec![0u32; (need as usize).div_ceil(4) + 1];
        let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
        (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
        SetupDiGetDeviceInterfaceDetailW(set, &did, Some(detail), need, None, None).ok()?;
        let p = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
        let max = (need as usize - 4) / 2;
        let mut v: Vec<u16> = Vec::with_capacity(max + 1);
        for i in 0..max {
            let c = *p.add(i);
            if c == 0 {
                break;
            }
            v.push(c);
        }
        v.push(0);
        Some(v)
    }
}
