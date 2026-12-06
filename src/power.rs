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

/// Built-in Windows power plans, used where the power mode slider isn't available
/// (most desktop PCs): Power saver, Balanced, High performance (same order as MODES).
const PLANS: [GUID; 3] = [
    GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a),
    GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e),
    GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c),
];
/// "Ultimate performance" counts as Performance.
const ULTIMATE: GUID = GUID::from_u128(0xe9a42b02_d5df_448d_aa00_03f14749eb61);

fn active_plan() -> Option<GUID> {
    unsafe {
        let mut p: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut p).is_err() || p.is_null() {
            return None;
        }
        let g = *p;
        let _ = LocalFree(Some(HLOCAL(p as _)));
        Some(g)
    }
}

fn plan_name(g: &GUID) -> Option<String> {
    unsafe {
        let mut n = 0u32;
        let _ = PowerReadFriendlyName(None, Some(g), None, None, None, &mut n);
        if n == 0 {
            return None;
        }
        let mut buf = vec![0u16; (n as usize / 2).max(1)];
        if !PowerReadFriendlyName(None, Some(g), None, None, Some(buf.as_mut_ptr() as *mut u8), &mut n).is_ok() {
            return None;
        }
        Some(String::from_utf16_lossy(&buf).trim_end_matches('\0').to_string())
    }
}

/// Which built-in plan (index into MODES) a plan is: by its id, or by its name
/// (a copy of a built-in plan keeps the name but gets a new id).
fn plan_mode(g: &GUID) -> Option<usize> {
    if *g == ULTIMATE {
        return Some(2);
    }
    if let Some(i) = PLANS.iter().position(|p| p == g) {
        return Some(i);
    }
    let name = plan_name(g)?;
    PLANS.iter().position(|p| plan_name(p).is_some_and(|n| n == name))
}

/// Index into MODES of the mode in effect, or None if Windows doesn't report one.
pub fn current_mode() -> Option<usize> {
    // on a plan other than Balanced the slider does nothing: the plan decides
    if let Some(g) = active_plan() {
        match plan_mode(&g) {
            Some(1) | None => {}
            m => return m,
        }
    }
    let mut g = GUID::zeroed();
    if unsafe { PowerGetEffectiveOverlayScheme(&mut g) } != 0 {
        return Some(1);
    }
    if g == BETTER_PERF {
        return Some(1);
    }
    MODES.iter().position(|m| m.2 == g).or(Some(1))
}

/// Config names for the modes, same order as MODES.
pub const KEYS: [&str; 3] = ["efficiency", "balanced", "performance"];

pub fn index_of(key: &str) -> Option<usize> {
    KEYS.iter().position(|k| k.eq_ignore_ascii_case(key.trim()))
}

pub fn set_mode(i: usize) -> bool {
    let Some(m) = MODES.get(i) else { return false };
    // laptops: the power mode slider, on the Balanced plan
    let on_balanced = active_plan().is_some_and(|g| plan_mode(&g) == Some(1));
    if on_balanced && unsafe { PowerSetActiveOverlayScheme(m.2) } == 0 {
        let mut g = GUID::zeroed();
        if unsafe { PowerGetEffectiveOverlayScheme(&mut g) } == 0 && g == m.2 {
            return true;
        }
    }
    // desktops (no slider): switch the power plan instead
    set_plan_mode(i)
}

/// Make the built-in plan for mode `i` active. A hidden one (common on new PCs) is
/// added once from Windows' own template, just like "powercfg -duplicatescheme".
fn set_plan_mode(i: usize) -> bool {
    let want = PLANS[i];
    let have = plans().into_iter().map(|p| p.0).find(|g| plan_mode(g) == Some(i) && (i != 2 || *g != ULTIMATE) || *g == want);
    let g = match have {
        Some(g) => g,
        None => unsafe {
            let mut out: *mut GUID = std::ptr::null_mut();
            if PowerDuplicateScheme(None, &want, &mut out).is_err() || out.is_null() {
                return false;
            }
            let g = *out;
            let _ = LocalFree(Some(HLOCAL(out as _)));
            g
        },
    };
    let ok = unsafe { PowerSetActiveScheme(None, Some(&g)).is_ok() };
    if ok && i == 1 {
        // back on Balanced: the slider's middle setting
        unsafe {
            let _ = PowerSetActiveOverlayScheme(GUID::zeroed());
        }
    }
    ok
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
