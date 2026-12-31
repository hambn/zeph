//! Files dragged from the panel to another program.
//!
//! Windows does nearly all of it: what is dragged is the same object that the
//! Explorer would drag. The panel is hidden once the pointer has left it, as it
//! would stand in the way of where they are meant to go.

use super::api::*;
use super::clipboard::{GlobalLock, GlobalSize, GlobalUnlock, RegisterClipboardFormatW};
use super::desk::{self, desk};
use super::pixels::Picture;
use super::{input, panel};
use host::{Event, Sticker};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use sys::call;
use sys::windows::com::{Com, Guid};
use sys::windows::{Handle, backslashes, wide};

/// Asks for it to begin.
pub const BEGIN: u32 = 0x8003;
/// Looks where the pointer is, by a timer of the window.
pub const LOOK: usize = 2;

#[link(name = "ole32", kind = "raw-dylib")]
unsafe extern "system" {
    fn OleInitialize(reserved: *mut c_void) -> i32;
    fn ReleaseStgMedium(m: *mut Given);
}

#[link(name = "shell32", kind = "raw-dylib")]
unsafe extern "system" {
    fn ILCreateFromPathW(path: *const u16) -> *mut c_void;
    fn ILFree(item: *mut c_void);
    fn SHCreateShellItemArrayFromIDLists(n: u32, items: *const *mut c_void, out: *mut *mut c_void) -> i32;
    fn SHDoDragDrop(h: Handle, data: *mut c_void, source: *mut c_void, allowed: u32, done: *mut u32) -> i32;
}

const DATA: Guid = Guid::new(0x0000010e_0000_0000_C000_000000000046);
/// Files, seen as what can be dragged.
const AS_DATA: Guid = Guid::new(0xb8c0bd9f_ed24_455c_83e6_d5390c4fe8c4);
const HELPER: Guid = Guid::new(0x4657278a_411b_11d2_839a_00c04fd918d0);
const PICTURES: Guid = Guid::new(0xde5bf786_477a_11d2_839d_00c04fd918d0);
/// Copy, move and link, as whoever takes them likes.
const ANY: u32 = 1 | 2 | 4;
const DROPPED: i32 = 0x0004_0100;

/// What goes along with the pointer.
#[repr(C)]
struct Along {
    size: Point,
    pointer: Point,
    bitmap: Handle,
    key: u32,
}

/// What to ask an object for: a kind of the clipboard, in memory.
#[repr(C)]
struct Form {
    kind: u16,
    device: *const c_void,
    aspect: u32,
    part: i32,
    medium: u32,
}

/// What it gives.
#[repr(C)]
struct Given {
    medium: u32,
    memory: Handle,
    owner: *mut c_void,
}

static WHAT: Mutex<Option<(Vec<String>, Sticker)>> = Mutex::new(None);
static ASIDE: AtomicBool = AtomicBool::new(false);
static UNDERWAY: AtomicBool = AtomicBool::new(false);

/// Whether the panel is out of the way for now.
pub fn aside() -> bool {
    ASIDE.load(Ordering::Acquire)
}

/// It lasts until they are let go, so nobody waits for it.
pub fn start(h: Handle, files: &[String], picture: Sticker) -> bool {
    *WHAT.lock().unwrap_or_else(|e| e.into_inner()) = Some((files.to_vec(), picture));
    unsafe { PostMessageW(h, BEGIN, 0, 0) != 0 }
}

pub fn begin(h: Handle) {
    let what = WHAT.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some((files, picture)) = what else { return };
    UNDERWAY.store(true, Ordering::Release);
    let arrived = carry(h, &files, picture);
    UNDERWAY.store(false, Ordering::Release);
    let here = desk().face.as_ref().is_some_and(|f| f.h == h);
    unsafe { KillTimer(h, LOOK) };
    if ASIDE.swap(false, Ordering::AcqRel) && here && !arrived {
        if let Some(f) = &mut desk().face {
            f.fresh = true;
        }
        panel::back(h);
        desk::tell(Event::Ready);
    }
    input::left();
    desk::tell(Event::Dragged(arrived));
}

fn carry(h: Handle, files: &[String], picture: Sticker) -> bool {
    let Some(data) = data(files) else { return false };
    unsafe {
        OleInitialize(null_mut());
        dress(&data, picture);
        ReleaseCapture();
        SetTimer(h, LOOK, 30, 0);
        let mut done = 0;
        let r = SHDoDragDrop(h, data.raw(), null_mut(), ANY, &mut done);
        r == DROPPED && (done != 0 || moved(&data))
    }
}

fn data(files: &[String]) -> Option<Com> {
    let items: Vec<_> = files.iter().map(|f| unsafe { ILCreateFromPathW(wide(&backslashes(f)).as_ptr()) }).filter(|p| !p.is_null()).collect();
    let all = Com::out(|p| unsafe { SHCreateShellItemArrayFromIDLists(items.len() as u32, items.as_ptr(), p) });
    for i in items {
        unsafe { ILFree(i) };
    }
    let all = all?;
    Com::out(|p| call!(all, 3, null_mut() => *mut c_void, &AS_DATA => *const Guid, &DATA => *const Guid, p => *mut *mut c_void))
}

/// Files that were moved are said to have had nothing done to them, so that
/// nobody deletes them a second time. What was really done is noted elsewhere.
fn moved(data: &Com) -> bool {
    let kind = unsafe { RegisterClipboardFormatW(wide("Logical Performed DropEffect").as_ptr()) };
    let (form, mut given) = (Form { kind: kind as u16, device: null(), aspect: 1, part: -1, medium: 1 }, Given { medium: 0, memory: 0, owner: null_mut() });
    if call!(data, 3, &form => *const Form, &mut given => *mut Given) < 0 {
        return false;
    }
    unsafe {
        let p = GlobalLock(given.memory).cast::<u32>();
        let done = !p.is_null() && GlobalSize(given.memory) >= 4 && *p != 0;
        GlobalUnlock(given.memory);
        ReleaseStgMedium(&mut given);
        done
    }
}

/// Without a picture of ours, Windows has one of its own.
fn dress(data: &Com, s: Sticker) {
    let Some(helper) = Com::create(&HELPER, &PICTURES) else { return };
    let Some(mut p) = Picture::new((s.w as i32, s.h as i32)) else { return };
    for (to, px) in p.pixels().iter_mut().zip(&s.px) {
        // It multiplies the clearness in by itself.
        let [b, g, r, a] = px.to_le_bytes();
        let of = |v: u8| (v as u32 * 255 / a.max(1) as u32).min(255) as u8;
        *to = u32::from_le_bytes([of(b), of(g), of(r), a]);
    }
    let along = Along { size: Point { x: s.w as i32, y: s.h as i32 }, pointer: Point::default(), bitmap: p.leave(), key: u32::MAX };
    let r = call!(helper, 3, &along => *const Along, data.raw() => *mut c_void);
    if r < 0 {
        unsafe { DeleteObject(along.bitmap) };
    }
}

/// Get out of the way as soon as the pointer is beside the panel. A last look
/// may still come after it is over.
pub fn look(h: Handle) {
    if !UNDERWAY.load(Ordering::Acquire) || aside() || panel::under_pointer() {
        return;
    }
    ASIDE.store(true, Ordering::Release);
    panel::vanish(h);
}
