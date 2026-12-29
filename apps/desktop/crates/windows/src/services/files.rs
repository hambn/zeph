//! Files in Explorer.

use std::ffi::c_void;
use std::ptr::null_mut;
use sys::windows::{backslashes, com, wide};

#[link(name = "shell32", kind = "raw-dylib")]
unsafe extern "system" {
    fn SHParseDisplayName(name: *const u16, bind: *mut c_void, out: *mut *mut c_void, ask: u32, told: *mut u32) -> i32;
    fn SHOpenFolderAndSelectItems(folder: *mut c_void, n: u32, items: *const *mut c_void, flags: u32) -> i32;
    fn ILFindLastID(list: *mut c_void) -> *mut c_void;
}

/// Something in the shell, by the numbers it goes by there.
struct List(*mut c_void);

impl List {
    fn of(path: &str) -> Option<List> {
        let mut p = null_mut();
        let ok = unsafe { SHParseDisplayName(wide(&backslashes(path)).as_ptr(), null_mut(), &mut p, 0, null_mut()) } >= 0;
        (ok && !p.is_null()).then_some(List(p))
    }
}

impl Drop for List {
    fn drop(&mut self) {
        unsafe { com::free(self.0) };
    }
}

/// Show files in their folders, selected. Whether that worked for all.
pub fn reveal(paths: &[String]) -> bool {
    com::begin();
    let mut folders: Vec<(String, Vec<List>)> = Vec::new();
    for p in paths {
        let (Some(i), up) = (List::of(p), engine::dirs::above(p)) else { return false };
        match folders.iter_mut().find(|f| f.0 == up) {
            Some(f) => f.1.push(i),
            None => folders.push((up, vec![i])),
        }
    }
    folders.iter().all(|(up, items)| {
        // A drive itself is shown among the other drives.
        let up = if up == "/" { "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}" } else { up };
        let last: Vec<_> = items.iter().map(|i| unsafe { ILFindLastID(i.0) }).collect();
        List::of(up).is_some_and(|f| unsafe { SHOpenFolderAndSelectItems(f.0, last.len() as u32, last.as_ptr(), 0) } >= 0)
    })
}
