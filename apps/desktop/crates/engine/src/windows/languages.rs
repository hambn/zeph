//! The names of languages, from the copy of ICU that comes with Windows.

use std::ffi::{CStr, c_char};
use sys::windows::text;

#[link(name = "icu", kind = "raw-dylib")]
unsafe extern "C" {
    fn uloc_getISOLanguages() -> *const *const c_char;
    fn uloc_getDisplayLanguage(locale: *const c_char, shown: *const c_char, out: *mut u16, cap: i32, status: *mut i32) -> i32;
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
