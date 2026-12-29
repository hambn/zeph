//! The windows that are open, as the taskbar would list them.

use super::api::*;
use super::desk;
use host::{Event, Window, WindowAction};
use std::ffi::c_void;
use sys::call;
use sys::windows::{Com, Guid, Handle, Owned, text, text_at};

#[repr(C)]
struct Property {
    of: Guid,
    id: u32,
}

const STORE: Guid = Guid::new(0x886d8eeb_8cf2_4446_8d02_cdba1dbdcf99);
/// The id a window's application goes by.
const APP: Property = Property { of: Guid::new(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), id: 5 };

#[link(name = "shell32", kind = "raw-dylib")]
unsafe extern "system" {
    fn SHGetPropertyStoreForWindow(h: Handle, iid: *const Guid, out: *mut *mut c_void) -> i32;
}

#[link(name = "ole32", kind = "raw-dylib")]
unsafe extern "system" {
    fn PropVariantClear(v: *mut [u64; 3]) -> i32;
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn OpenProcess(rights: u32, inherit: i32, pid: u32) -> Handle;
    fn QueryFullProcessImageNameW(h: Handle, how: u32, out: *mut u16, len: *mut u32) -> i32;
}

/// Hear of windows that come, go and change, while someone looks.
pub fn follow(on: bool) {
    unsafe { if on { RegisterShellHookWindow(desk::hidden()) } else { DeregisterShellHookWindow(desk::hidden()) } };
}

pub fn changed(code: usize) {
    // One came, went, came to the front or changed its title.
    if matches!(code & 0x7fff, 1 | 2 | 4 | 6) {
        desk::tell(Event::WindowsChanged);
    }
}

/// All of them, the one last used first.
pub fn list() -> Vec<Window> {
    unsafe extern "system" fn one(h: Handle, l: isize) -> i32 {
        unsafe { (*(l as *mut Vec<Handle>)).push(h) };
        1
    }
    let mut all: Vec<Handle> = Vec::new();
    unsafe { EnumWindows(one, &raw mut all as isize) };
    let mut out: Vec<Window> = Vec::new();
    for h in all.into_iter().filter(|h| listed(*h)) {
        let mut b = vec![0u16; unsafe { GetWindowTextLengthW(h) } as usize + 1];
        unsafe { GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32) };
        let title = text(&b);
        if title.is_empty() {
            continue;
        }
        let minimized = unsafe { IsIconic(h) } != 0;
        // They come from the front to the back.
        let active = !minimized && !out.iter().any(|w| w.active);
        out.push(Window { id: h.to_string(), title, app: application(h), active, minimized, desktop: String::new() });
    }
    out
}

/// Whether the taskbar has a button for it.
fn listed(h: Handle) -> bool {
    let mut hidden = 0u32;
    unsafe {
        let extra = GetWindowLongW(h, -20) as u32;
        let (tool, app) = (extra & 0x80 != 0, extra & 0x4_0000 != 0);
        // Those of the Store stay around, cloaked, when they are closed.
        DwmGetWindowAttribute(h, 14, (&raw mut hidden).cast(), 4);
        IsWindowVisible(h) != 0 && hidden == 0 && (app || !tool && GetWindow(h, 4) == 0)
    }
}

/// What its application is called among those that are installed: its id, or
/// else its program.
pub fn application(h: Handle) -> String {
    let id = Com::out(|p| unsafe { SHGetPropertyStoreForWindow(h, &STORE, p) }).and_then(|store| {
        let mut v = [0u64; 3];
        let ok = call!(store, 5, &APP => *const Property, &mut v => *mut [u64; 3]) >= 0 && v[0] as u16 == 31;
        let s = ok.then(|| unsafe { text_at(v[1] as *const u16) });
        unsafe { PropVariantClear(&mut v) };
        s.filter(|s| !s.is_empty())
    });
    id.unwrap_or_else(|| program_of(h).rsplit('\\').next().unwrap_or("").to_string())
}

pub fn program_of(h: Handle) -> String {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    let Some(p) = Owned::new(unsafe { OpenProcess(0x1000, 0, pid) }) else { return String::new() };
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    unsafe { QueryFullProcessImageNameW(p.0, 0, b.as_mut_ptr(), &mut n) };
    text(&b)
}

pub fn act(id: &str, action: WindowAction) {
    let Ok(h) = id.parse::<Handle>() else { return };
    unsafe {
        match action {
            WindowAction::Activate => {
                if IsIconic(h) != 0 {
                    PostMessageW(h, 0x112, 0xf120, 0);
                }
                SetForegroundWindow(h);
            }
            WindowAction::Close => _ = PostMessageW(h, 0x10, 0, 0),
            WindowAction::Minimize => _ = PostMessageW(h, 0x112, 0xf020, 0),
        }
    }
}

/// The same for the first window of an application. False when it has none.
pub fn act_on(app: &str, action: WindowAction) -> bool {
    let w = list().into_iter().find(|w| w.app.eq_ignore_ascii_case(app));
    w.inspect(|w| act(&w.id, action)).is_some()
}
