//! Windows power mode (the Settings > Power slider) and power plans.

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::System::Power::*;
use windows::core::GUID;

/// Windows 11 power modes, in slider order.
pub const MODES: [(&str, &str, GUID); 3] = [
    ("Efficiency", "Best power efficiency", GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a)),
    ("Balanced", "Balanced", GUID::zeroed()),
    ("Performance", "Best performance", GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238)),
];
/// Windows 10 also had "Better performance"; treat it as Balanced-plus when reading.
const BETTER_PERF: GUID = GUID::from_u128(0x3af9b8d9_7c97_431d_ad78_34a8bfea439f);

// The overlay ("power mode") functions are exported by powrprof.dll but are not in
// the Windows metadata, so declare them here. GUID by value matches the C signature.
#[link(name = "powrprof", kind = "raw-dylib")]
unsafe extern "system" {
    fn PowerGetEffectiveOverlayScheme(guid: *mut GUID) -> u32;
    fn PowerSetActiveOverlayScheme(guid: GUID) -> u32;
}

/// Index into MODES of the mode in effect, or None if Windows doesn't report one.
pub fn current_mode() -> Option<usize> {
    let mut g = GUID::zeroed();
    if unsafe { PowerGetEffectiveOverlayScheme(&mut g) } != 0 {
        return None;
    }
    if g == BETTER_PERF {
        return Some(1);
    }
    MODES.iter().position(|m| m.2 == g)
}

/// Config names for the modes, same order as MODES.
pub const KEYS: [&str; 3] = ["efficiency", "balanced", "performance"];

pub fn index_of(key: &str) -> Option<usize> {
    KEYS.iter().position(|k| k.eq_ignore_ascii_case(key.trim()))
}

pub fn set_mode(i: usize) -> bool {
    MODES.get(i).is_some_and(|m| unsafe { PowerSetActiveOverlayScheme(m.2) } == 0)
}

/// All power plans: (guid, name, active).
pub fn plans() -> Vec<(GUID, String, bool)> {
    let mut out = Vec::new();
    unsafe {
        let mut active: *mut GUID = std::ptr::null_mut();
        let act = if PowerGetActiveScheme(None, &mut active).is_ok() && !active.is_null() {
            let g = *active;
            let _ = LocalFree(Some(HLOCAL(active as _)));
            Some(g)
        } else {
            None
        };
        for i in 0..32 {
            let mut g = GUID::zeroed();
            let mut sz = size_of::<GUID>() as u32;
            if PowerEnumerate(None, None, None, ACCESS_SCHEME, i, Some(&mut g as *mut GUID as *mut u8), &mut sz).is_err() {
                break;
            }
            let mut nsz = 0u32;
            let _ = PowerReadFriendlyName(None, Some(&g), None, None, None, &mut nsz);
            let mut buf = vec![0u16; (nsz as usize / 2).max(1)];
            let name = if PowerReadFriendlyName(None, Some(&g), None, None, Some(buf.as_mut_ptr() as *mut u8), &mut nsz).is_ok() {
                String::from_utf16_lossy(&buf).trim_end_matches('\0').to_string()
            } else {
                format!("{g:?}")
            };
            out.push((g, name, act == Some(g)));
        }
    }
    out
}

pub fn set_plan(g: &GUID) {
    unsafe {
        let _ = PowerSetActiveScheme(None, Some(g));
    }
}
