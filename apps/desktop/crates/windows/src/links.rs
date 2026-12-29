//! Links in the Start menu: the small files that make a program one of the
//! applications there.

use std::ffi::c_void;
use std::io;
use std::path::Path;
use sys::call;
use sys::windows::{Com, Guid, backslashes, wide};

const LINK: Guid = Guid::new(0x00021401_0000_0000_C000_000000000046);
const SHELL_LINK: Guid = Guid::new(0x000214F9_0000_0000_C000_000000000046);
const STORE: Guid = Guid::new(0x886D8EEB_8CF2_4446_8D02_CDBA1DBDCF99);
const FILE: Guid = Guid::new(0x0000010b_0000_0000_C000_000000000046);

#[repr(C)]
struct Property {
    of: Guid,
    id: u32,
}

const APP: Property = Property { of: Guid::new(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), id: 5 };

/// What a link says and does.
pub struct Link<'a> {
    pub program: &'a Path,
    pub arguments: &'a str,
    pub about: &'a str,
    /// What the taskbar knows the application by.
    pub id: &'a str,
}

/// Write it, in place of one that is there.
pub fn make(at: &Path, l: &Link) -> io::Result<()> {
    let path = |p: &Path| wide(&backslashes(&p.to_string_lossy()));
    let (program, dir, to) = (path(l.program), path(l.program.parent().unwrap_or(l.program)), path(at));
    let (args, about, id) = (wide(l.arguments), wide(l.about), wide(l.id));
    if let Some(d) = at.parent() {
        std::fs::create_dir_all(d)?;
    }
    let made = || {
        let link = Com::create(&LINK, &SHELL_LINK)?;
        let ok = [
            call!(link, 20, program.as_ptr() => *const u16),
            call!(link, 9, dir.as_ptr() => *const u16),
            call!(link, 11, args.as_ptr() => *const u16),
            call!(link, 7, about.as_ptr() => *const u16),
            call!(link, 17, program.as_ptr() => *const u16, 0 => i32),
        ];
        let store = link.query(&STORE)?;
        // Text, as one value that can be of many kinds.
        let value: [usize; 3] = [31, id.as_ptr() as usize, 0];
        let named = [call!(store, 6, &APP => *const Property, value.as_ptr().cast() => *const c_void), call!(store, 7)];
        let file = link.query(&FILE)?;
        (ok.iter().chain(&named).all(|r| *r >= 0) && call!(file, 6, to.as_ptr() => *const u16, 1 => i32) >= 0).then_some(())
    };
    made().ok_or_else(|| io::Error::other(format!("Windows would not write {}", at.display())))
}
