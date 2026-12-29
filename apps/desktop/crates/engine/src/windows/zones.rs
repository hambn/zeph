//! Time zones, from the copy of ICU that comes with Windows.

use crate::time::Zone;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};
use sys::windows::registry::{self, Root};
use sys::windows::{text, wide};

#[link(name = "icu", kind = "raw-dylib")]
unsafe extern "C" {
    fn ucal_open(zone: *const u16, len: i32, locale: *const c_char, sort: i32, status: *mut i32) -> *mut c_void;
    fn ucal_close(c: *mut c_void);
    fn ucal_setMillis(c: *mut c_void, t: f64, status: *mut i32);
    fn ucal_get(c: *const c_void, field: i32, status: *mut i32) -> i32;
    fn ucal_getTimeZoneTransitionDate(c: *const c_void, sort: i32, out: *mut f64, status: *mut i32) -> i8;
    fn ucal_getTimeZoneDisplayName(c: *const c_void, sort: i32, locale: *const c_char, out: *mut u16, len: i32, status: *mut i32) -> i32;
    fn ucal_getTimeZoneIDForWindowsID(name: *const u16, len: i32, region: *const c_char, out: *mut u16, cap: i32, status: *mut i32) -> i32;
    fn ucal_openTimeZoneIDEnumeration(sort: i32, region: *const c_char, offset: *const i32, status: *mut i32) -> *mut c_void;
    fn uenum_next(e: *mut c_void, len: *mut i32, status: *mut i32) -> *const c_char;
    fn uenum_close(e: *mut c_void);
    fn uloc_getISOCountries() -> *const *const c_char;
    fn uloc_getDisplayCountry(locale: *const c_char, shown: *const c_char, out: *mut u16, cap: i32, status: *mut i32) -> i32;
}

/// This computer's, read again only when it was set to another.
pub fn local() -> Option<Zone> {
    named(&here())
}

/// The zone called so: "Europe/Berlin".
pub fn named(name: &str) -> Option<Zone> {
    static READ: Mutex<Option<HashMap<String, Option<Zone>>>> = Mutex::new(None);
    if name.is_empty() {
        return None;
    }
    READ.lock().unwrap().get_or_insert_default().entry(name.to_string()).or_insert_with(|| read(name)).clone()
}

fn read(name: &str) -> Option<Zone> {
    let id = wide(name);
    let mut bad = 0;
    unsafe {
        let c = ucal_open(id.as_ptr(), id.len() as i32 - 1, c"en".as_ptr(), 1, &mut bad);
        if c.is_null() || bad > 0 {
            return None;
        }
        let names = [short(c, 1), short(c, 3)];
        let mut changes: Vec<(i64, i32, String)> = Vec::new();
        // A name that ICU does not know gives a clock without an offset.
        let real = !(names[0].is_empty() || names[0] == "GMT" && !["GMT", "UTC", "London", "Greenwich", "Etc/", "Africa/", "Atlantic/", "Europe/", "America/Danmarkshavn", "Antarctica/"].iter().any(|n| name.contains(n)));
        let mut now = 0.0;
        while real && changes.len() < 400 {
            ucal_setMillis(c, now, &mut bad);
            let (zone, summer) = (ucal_get(c, 15, &mut bad), ucal_get(c, 16, &mut bad));
            let at = if changes.is_empty() { i64::MIN } else { (now / 1000.0) as i64 };
            changes.push((at, (zone + summer) / 1000, names[(summer != 0) as usize].clone()));
            // Past 2100 nobody asks.
            if ucal_getTimeZoneTransitionDate(c, 0, &mut now, &mut bad) == 0 || bad > 0 || now > 4_102_444_800_000.0 {
                break;
            }
        }
        ucal_close(c);
        real.then_some(Zone { changes, rule: String::new() })
    }
}

/// "CET": English as written somewhere where people use that name.
fn short(c: *const c_void, sort: i32) -> String {
    let mut first = String::new();
    for l in [c"en_US", c"en_GB", c"en_AU", c"en_NZ", c"en_IN", c"en_ZA"] {
        let (mut out, mut bad) = ([0u16; 64], 0);
        unsafe { ucal_getTimeZoneDisplayName(c, sort, l.as_ptr(), out.as_mut_ptr(), 63, &mut bad) };
        let n = text(&out);
        if !n.starts_with("GMT") || n == "GMT" {
            return n;
        }
        if first.is_empty() {
            first = n;
        }
    }
    first
}

/// The name of the zone of this computer: "Europe/Berlin".
pub fn here() -> String {
    const AT: &str = "SYSTEM\\CurrentControlSet\\Control\\TimeZoneInformation";
    static LAST: Mutex<(String, String)> = Mutex::new((String::new(), String::new()));
    let own = registry::string(Root::Machine, AT, "TimeZoneKeyName").unwrap_or_default();
    let mut last = LAST.lock().unwrap();
    if last.0 != own {
        // The same clock has another name in each country.
        let region = registry::string(Root::User, "Control Panel\\International\\Geo", "Name").and_then(|r| CString::new(r).ok()).unwrap_or_default();
        let (name, mut out, mut bad) = (wide(&own), [0u16; 128], 0);
        unsafe { ucal_getTimeZoneIDForWindowsID(name.as_ptr(), -1, region.as_ptr(), out.as_mut_ptr(), 127, &mut bad) };
        *last = (own, if bad > 0 { String::new() } else { text(&out) });
    }
    last.1.clone()
}

/// Every country: its two letters and its name.
pub fn countries() -> &'static [(String, String)] {
    static ALL: OnceLock<Vec<(String, String)>> = OnceLock::new();
    ALL.get_or_init(|| unsafe {
        let list = uloc_getISOCountries();
        (0..)
            .map_while(|i| Some(*list.add(i)).filter(|p| !p.is_null()))
            .filter_map(|p| {
                let code = CStr::from_ptr(p).to_str().ok()?;
                let (mut out, mut bad) = ([0u16; 128], 0);
                uloc_getDisplayCountry(CString::new(format!("und_{code}")).ok()?.as_ptr(), c"en".as_ptr(), out.as_mut_ptr(), 127, &mut bad);
                Some((code.to_string(), text(&out))).filter(|c| !c.1.is_empty())
            })
            .collect()
    })
}

/// Where most people of a country live, when that is not its first zone by name.
const MAIN: [&str; 17] = [
    "America/New_York", "America/Toronto", "America/Sao_Paulo", "America/Santiago", "America/Mexico_City", "America/Nuuk", "Asia/Nicosia", "Asia/Ulaanbaatar", "Australia/Sydney", "Europe/Kiev",
    "Europe/Kyiv", "Europe/Lisbon", "Europe/Madrid", "Europe/Moscow", "Pacific/Majuro", "Pacific/Port_Moresby", "Pacific/Tahiti",
];

/// Every zone with the country it is in, a country's main ones first.
pub fn zones() -> &'static [(String, String)] {
    static ALL: OnceLock<Vec<(String, String)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut v: Vec<(String, String)> = Vec::new();
        for (code, _) in countries() {
            // First each place by its one name, then what else it was called.
            for sort in [2, 0] {
                let mut here = listed(sort, code);
                here.sort_by_key(|z| !MAIN.contains(&z.as_str()));
                for z in here {
                    let place = z.split_once('/').is_some_and(|z| !["US", "Etc", "SystemV", "Canada", "Mexico", "Brazil", "Chile"].contains(&z.0));
                    if place && !v.iter().any(|o| o.1 == z) {
                        v.push((code.clone(), z));
                    }
                }
            }
        }
        v
    })
}

fn listed(sort: i32, region: &str) -> Vec<String> {
    let (mut bad, mut v) = (0, Vec::new());
    let region = CString::new(region).unwrap_or_default();
    unsafe {
        let e = ucal_openTimeZoneIDEnumeration(sort, region.as_ptr(), null(), &mut bad);
        while !e.is_null() && bad <= 0 {
            let p = uenum_next(e, null_mut(), &mut bad);
            if p.is_null() {
                break;
            }
            v.push(CStr::from_ptr(p).to_string_lossy().into_owned());
        }
        if !e.is_null() {
            uenum_close(e);
        }
    }
    v
}
