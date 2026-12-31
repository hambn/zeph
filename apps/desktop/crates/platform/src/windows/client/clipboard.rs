//! Copying, and what others copied.

use super::desk::{self, desk};
use host::{Clip, Event};
use paint::{bmp, picture::Picture, png};
use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use sys::windows::{Handle, backslashes, slashes, text_at, wide};

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn AddClipboardFormatListener(h: Handle) -> i32;
    fn OpenClipboard(h: Handle) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn GetClipboardData(format: u32) -> Handle;
    fn SetClipboardData(format: u32, data: Handle) -> Handle;
    fn IsClipboardFormatAvailable(format: u32) -> i32;
    pub(super) fn RegisterClipboardFormatW(name: *const u16) -> u32;
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, len: usize) -> Handle;
    pub(super) fn GlobalLock(h: Handle) -> *mut c_void;
    pub(super) fn GlobalUnlock(h: Handle) -> i32;
    pub(super) fn GlobalSize(h: Handle) -> usize;
}

#[link(name = "shell32", kind = "raw-dylib")]
unsafe extern "system" {
    fn DragQueryFileW(drop: Handle, i: u32, out: *mut u16, len: u32) -> u32;
}

const TEXT: u32 = 13;
const BITMAP: u32 = 8;
const FILES: u32 = 15;
/// The most of one copy that is kept.
const LIMIT: usize = 32 << 20;

fn format(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) }
}

/// What marks a copy as made by this very process. The launcher and the app
/// are two programs, and each sees the other's.
fn own_mark() -> u32 {
    format(&format!("Zeph {}", std::process::id()))
}

/// The clipboard, open. Only one program can have it at a time.
struct Open;

impl Open {
    fn new() -> Option<Open> {
        for _ in 0..20 {
            if unsafe { OpenClipboard(desk::hidden()) } != 0 {
                return Some(Open);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }

    fn has(&self, format: u32) -> bool {
        unsafe { IsClipboardFormatAvailable(format) != 0 }
    }

    fn bytes(&self, format: u32) -> Option<Vec<u8>> {
        unsafe {
            let h = GetClipboardData(format);
            let n = if h == 0 { 0 } else { GlobalSize(h) };
            if n == 0 || n > LIMIT * 4 {
                return None;
            }
            let p = GlobalLock(h);
            if p.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts(p.cast::<u8>(), n).to_vec();
            GlobalUnlock(h);
            Some(v)
        }
    }

    fn put(&self, format: u32, bytes: &[u8]) {
        unsafe {
            let h = GlobalAlloc(2, bytes.len().max(1));
            let p = GlobalLock(h);
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.cast(), bytes.len());
                GlobalUnlock(h);
                // From now on it belongs to Windows.
                SetClipboardData(format, h);
            }
        }
    }

    fn files(&self) -> Vec<String> {
        unsafe {
            let h = GetClipboardData(FILES);
            let n = if h == 0 { 0 } else { DragQueryFileW(h, u32::MAX, std::ptr::null_mut(), 0) };
            (0..n)
                .map(|i| {
                    let mut b = vec![0u16; DragQueryFileW(h, i, std::ptr::null_mut(), 0) as usize + 1];
                    DragQueryFileW(h, i, b.as_mut_ptr(), b.len() as u32);
                    slashes(&text_at(b.as_ptr()))
                })
                .collect()
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

/// Hear of every copy from now on, and of the one that is there.
pub fn follow() {
    desk::ask(|| unsafe { AddClipboardFormatListener(desk::hidden()) });
    look();
}

pub fn message(what: u32) -> Option<isize> {
    if what != 0x31d {
        return None;
    }
    look();
    Some(0)
}

/// Read what is there now, apart from everything else: the program it is from
/// may take its time to hand it over.
fn look() {
    static LOOKS: AtomicBool = AtomicBool::new(false);
    static AGAIN: AtomicBool = AtomicBool::new(false);
    AGAIN.store(true, Ordering::Release);
    if LOOKS.swap(true, Ordering::AcqRel) {
        return;
    }
    let pictures = !desk().no_pictures;
    let looks = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
        loop {
            while AGAIN.swap(false, Ordering::AcqRel) {
                if let Some(c) = read(pictures) {
                    desk::tell(Event::Copied(c));
                }
            }
            LOOKS.store(false, Ordering::Release);
            // One that came just now found this still looking.
            if !AGAIN.load(Ordering::Acquire) || LOOKS.swap(true, Ordering::AcqRel) {
                return;
            }
        }
    });
    if looks.is_err() {
        LOOKS.store(false, Ordering::Release);
    }
}

fn read(pictures: bool) -> Option<Clip> {
    let open = Open::new()?;
    // Password managers ask that what they copy is not kept.
    if open.has(own_mark()) || open.has(format("ExcludeClipboardContentFromMonitorProcessing")) || open.has(format("Clipboard Viewer Ignore")) {
        return None;
    }
    if open.bytes(format("CanIncludeInClipboardHistory")).is_some_and(|b| b.iter().all(|b| *b == 0)) {
        return None;
    }
    if open.has(FILES) {
        let v = open.files();
        return (!v.is_empty()).then_some(Clip::Files(v));
    }
    // A table of numbers offers a picture of itself as well.
    if open.has(TEXT) {
        let b = open.bytes(TEXT).filter(|b| b.len() <= LIMIT)?;
        let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        // Lines end here as everywhere else in this program.
        let t = String::from_utf16_lossy(&units).replace("\r\n", "\n");
        return (!t.is_empty()).then_some(Clip::Text(t));
    }
    if !pictures {
        return None;
    }
    let image = |d: Vec<u8>| Some(Clip::Image(Arc::new(d), "image/png".into()));
    if let Some(d) = open.bytes(format("PNG")).filter(|d| d.starts_with(b"\x89PNG") && d.len() <= LIMIT) {
        return image(d);
    }
    let d = open.bytes(BITMAP)?;
    drop(open);
    let p = bmp::read(&d, None)?;
    image(png::encode(p.w, p.h, &p.px))
}

/// Put something there for everyone to paste.
pub fn copy(c: &Clip) {
    // What takes long is done before anyone has to wait for the clipboard.
    let bitmap = match c {
        Clip::Image(d, _) => Picture::decode(d, 0).map(|p| bitmap(&p)),
        _ => None,
    };
    let Some(open) = Open::new() else { return };
    unsafe { EmptyClipboard() };
    let text = |t: &str| open.put(TEXT, &wide(t).into_iter().flat_map(u16::to_le_bytes).collect::<Vec<u8>>());
    match c {
        Clip::Text(t) => text(&t.replace("\r\n", "\n").replace('\n', "\r\n")),
        Clip::Image(d, kind) => {
            if kind == "image/png" {
                open.put(format("PNG"), d);
            }
            if let Some(b) = bitmap {
                open.put(BITMAP, &b);
            }
        }
        Clip::Files(v) => {
            // Where the list begins, a point, and that it is UTF-16.
            let mut b: Vec<u8> = [20u32, 0, 0, 0, 1].into_iter().flat_map(u32::to_le_bytes).collect();
            b.extend(v.iter().flat_map(|p| wide(&backslashes(p))).chain([0]).flat_map(u16::to_le_bytes));
            open.put(FILES, &b);
            // To be copied where they are pasted, not moved.
            open.put(format("Preferred DropEffect"), &1u32.to_le_bytes());
        }
    }
    open.put(own_mark(), &[1]);
}

/// The plain picture of the clipboard, from the bottom up.
fn bitmap(p: &Picture) -> Vec<u8> {
    let mut b: Vec<u8> = [40u32, p.w as u32, p.h as u32, 1 | 32 << 16, 0, (p.w * p.h * 4) as u32, 0, 0, 0, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    for row in p.px.chunks_exact(p.w).rev() {
        for px in row {
            // On white, as programs that read this don't know of clear parts.
            let [blue, green, red, a] = px.to_le_bytes();
            let on = |v: u8| v.saturating_add(255 - a);
            b.extend([on(blue), on(green), on(red), 0]);
        }
    }
    b
}
