//! The names of languages, from the copy of ICU that comes with Windows.

use std::ffi::{CStr, c_char};
use sys::windows::text;

#[link(name = "icu", kind = "raw-dylib")]
unsafe extern "C" {
    fn uloc_getISOLanguages() -> *const *const c_char;
    fn uloc_getDisplayLanguage(locale: *const c_char, shown: *const c_char, out: *mut u16, cap: i32, status: *mut i32) -> i32;
}

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetKeyboardLayoutList(count: i32, list: *mut usize) -> i32;
}

/// Every language that has a code of two letters: its name and that code.
pub fn all() -> Vec<(String, String)> {
    unsafe {
        let list = uloc_getISOLanguages();
        (0..)
            .map_while(|i| Some(*list.add(i)).filter(|p| !p.is_null()))
            .filter_map(|p| {
                let code = CStr::from_ptr(p).to_str().ok().filter(|c| c.len() == 2)?;
                let (mut out, mut bad) = ([0u16; 128], 0);
                uloc_getDisplayLanguage(p, c"en".as_ptr(), out.as_mut_ptr(), 127, &mut bad);
                Some((text(&out), code.to_string())).filter(|l| l.0 != l.1)
            })
            .collect()
    }
}

/// The codes of the languages that this computer is set to, and of those it
/// has keys for.
pub fn mine() -> Vec<String> {
    // LOCALE_SISO639LANGNAME
    let mut v: Vec<String> = sys::windows::shared::locale(0x59).into_iter().collect();
    let mut keys = [0usize; 32];
    let n = unsafe { GetKeyboardLayoutList(keys.len() as i32, keys.as_mut_ptr()) };
    v.extend(keys.iter().take(n.max(0) as usize).filter_map(|k| typed(*k as u16)).map(String::from));
    v.sort();
    v.dedup();
    v
}

/// The language of a keyboard, where that is not in Latin letters.
fn typed(id: u16) -> Option<&'static str> {
    Some(match id & 0x3ff {
        0x01 => "ar",
        0x02 => "bg",
        0x08 => "el",
        0x11 => "ja",
        0x12 => "ko",
        0x19 => "ru",
        // Serbian is written in both, and Croatian has the same number.
        0x1a if matches!(id >> 10, 3 | 7 | 10 | 12) => "sr",
        0x1e => "th",
        0x20 => "ur",
        0x22 => "uk",
        0x23 => "be",
        0x28 => "tg",
        0x29 => "fa",
        0x2f => "mk",
        0x39 => "hi",
        0x3f => "kk",
        0x40 => "ky",
        0x49 => "ta",
        0x4a => "te",
        0x4e => "mr",
        0x50 => "mn",
        0x61 => "ne",
        0x63 => "ps",
        0x80 => "ug",
        _ => return None,
    })
}
