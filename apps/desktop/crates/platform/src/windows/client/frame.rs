//! The app's own window: one like any other, whose title bar the program draws
//! itself. Its edges, its shadow and the way it snaps stay those of Windows.

use super::api::*;
use super::desk::{self, Face, WINDOW_CLASS, desk};
use super::{input, panel};
use host::{Button, Event, Part, Shape};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use sys::windows::{Handle, wide};

/// With a title, edges, and what can be made small and large.
const WINDOW: u32 = 0x00c7_0000;
/// With a menu too. The three buttons that come with it would shine through
/// ours, so the window only has it until the menu is there.
const WITH_MENU: u32 = 0x0008_0000;
/// How much at the top can be pulled.
const EDGE: f32 = 6.0;
const FILLS: usize = 9;
/// Asks for the menu of the window.
pub const MENU: u32 = 0x8002;

/// Unseen until its first picture, so that it doesn't flash.
static CLOAKED: AtomicBool = AtomicBool::new(false);

pub fn open(title: &str, (w, h): (u32, u32), min: (u32, u32), glass: bool) -> bool {
    let (work, scale) = panel::screen();
    // The edges at the sides and below are outside of what shows.
    let edge = edge(scale);
    let (inner_w, inner_h) = ((w as f32 * scale).round() as i32, (h as f32 * scale).round() as i32);
    let (all_w, all_h) = (inner_w + edge * 2, inner_h + edge);
    let (left, top) = (work.left + (work.wide() - all_w) / 2, work.top + ((work.high() - all_h) / 2).max(0));
    let h = desk::window(WINDOW_CLASS, title, 0, WINDOW | WITH_MENU, Rect { left, top, right: left + all_w, bottom: top + all_h }, 0);
    if h == 0 {
        return false;
    }
    desk().face = Some(Face { h, glass: 0, window: true, scale, at: (0, 0), size: (inner_w, inner_h), fresh: true, shapes: Vec::new(), inside: false, min, maximize: Shape::default(), maximized: false });
    let on = 1u32;
    unsafe {
        DwmSetWindowAttribute(h, 13, &on, 4);
        ITS_MENU.store(GetSystemMenu(h, 0), Ordering::Relaxed);
        SetWindowLongPtrW(h, -16, WINDOW as isize);
        CLOAKED.store(true, Ordering::Relaxed);
        dress(h, glass);
        // Now that the top is ours.
        SetWindowPos(h, 0, 0, 0, 0, 0, 0x27);
        ShowWindow(h, 5);
        panel::to_front(h);
    }
    true
}

/// The menu of the window, once it has one.
static ITS_MENU: AtomicIsize = AtomicIsize::new(0);

/// Glass behind all of it, or nothing.
pub fn dress(h: Handle, glass: bool) {
    let kind = if glass { 3u32 } else { 1 };
    // No caption colour: the picture is all there is.
    let (all, clear) = (Margins(if glass { [-1; 4] } else { [0, 0, 1, 0] }), 0xffff_fffeu32);
    unsafe {
        DwmExtendFrameIntoClientArea(h, &all);
        DwmSetWindowAttribute(h, 38, &kind, 4);
        DwmSetWindowAttribute(h, 35, &clear, 4);
    }
}

/// Light or dark edges, as what is inside.
pub fn darken(h: Handle, dark: bool) {
    let v = dark as u32;
    unsafe { DwmSetWindowAttribute(h, 20, &v, 4) };
}

pub fn close() {
    if let Some(f) = desk().face.take() {
        unsafe { DestroyWindow(f.h) };
    }
}

fn edge(scale: f32) -> i32 {
    let dpi = (scale * 96.0).round() as u32;
    unsafe { GetSystemMetricsForDpi(33, dpi) + GetSystemMetricsForDpi(92, dpi) }
}

/// Put the new parts of a picture on it.
pub fn present(dc: Handle, parts: &[Part]) {
    if parts.is_empty() {
        return;
    }
    let Some(window) = desk().face.as_ref().map(|f| f.h) else { return };
    unsafe {
        let to = GetDC(window);
        for [l, t, r, b] in parts.iter().copied() {
            BitBlt(to, l, t, r - l, b - t, dc, l, t, 0x00cc_0020);
        }
        ReleaseDC(window, to);
        GdiFlush();
        if CLOAKED.swap(false, Ordering::Relaxed) {
            let off = 0u32;
            DwmSetWindowAttribute(window, 13, &off, 4);
        }
    }
}

/// Let the pointer that is pressed carry the window or pull one of its edges.
pub fn pull(h: Handle, part: usize) {
    unsafe {
        ReleaseCapture();
        PostMessageW(h, 0xa1, part, 0);
    }
}

/// The menu Windows has for a window, at a place in it.
fn menu(h: Handle, x: i32, y: i32) {
    let mut p = Point { x, y };
    unsafe {
        ClientToScreen(h, &mut p);
        let (menu, full) = (ITS_MENU.load(Ordering::Relaxed), IsZoomed(h) != 0);
        // Restore, move, size, minimize, maximize.
        for (item, on) in [(0xf120, full), (0xf010, !full), (0xf000, !full), (0xf020, true), (0xf030, !full)] {
            EnableMenuItem(menu, item, !on as u32);
        }
        let chosen = TrackPopupMenu(menu, 0x102, p.x, p.y, 0, h, std::ptr::null());
        if chosen != 0 {
            PostMessageW(h, 0x112, chosen as usize, 0);
        }
    }
}

pub fn message(h: Handle, what: u32, w: usize, l: isize) -> Option<isize> {
    let on_screen = || Point { x: (l & 0xffff) as i16 as i32, y: (l >> 16) as i16 as i32 };
    let to_window = |mut p: Point| {
        unsafe { ScreenToClient(h, &mut p) };
        p
    };
    match what {
        // The size of what is inside: everything but the edges that show nothing.
        0x083 if w == 1 => {
            let r = l as *mut Rect;
            unsafe {
                let top = (*r).top;
                DefWindowProcW(h, what, w, l);
                // A window that fills the screen reaches beyond it.
                (*r).top = if IsZoomed(h) != 0 { top + edge(GetDpiForWindow(h) as f32 / 96.0) } else { top };
            }
            Some(0)
        }
        0x084 => {
            let part = unsafe { DefWindowProcW(h, what, w, l) };
            if part != 1 {
                return Some(part);
            }
            let p = to_window(on_screen());
            let d = desk();
            let f = d.face.as_ref()?;
            let (x, y, s) = (p.x as f32 / f.scale, p.y as f32 / f.scale, f.maximize);
            Some(if !f.maximized && y < EDGE {
                12
            } else if (s.x..s.x + s.w).contains(&x) && (s.y..s.y + s.h).contains(&y) {
                FILLS as isize
            } else {
                1
            })
        }
        // Windows shows its choices for the size over this button, so it is not
        // simply a part of the inside.
        0x0a0 if w == FILLS => {
            let p = to_window(on_screen());
            input::moved(h, p.x, p.y, true);
            Some(0)
        }
        0x0a1 | 0x0a2 if w == FILLS => {
            desk::tell(if what == 0xa1 { Event::Press(Button::Left) } else { Event::Release(Button::Left) });
            Some(0)
        }
        0x2a2 => {
            input::left();
            None
        }
        0x005 if w != 1 => {
            sized((l & 0xffff) as i32, (l >> 16) as i32 & 0xffff, w == 2);
            Some(0)
        }
        0x024 => {
            let d = desk();
            let f = d.face.as_ref()?;
            let (scale, min) = (f.scale, f.min);
            drop(d);
            let edge = edge(scale);
            let limits = unsafe { &mut *(l as *mut Limits) };
            limits.least = Point { x: (min.0 as f32 * scale) as i32 + edge * 2, y: (min.1 as f32 * scale) as i32 + edge };
            Some(0)
        }
        0x2e0 => {
            if let Some(f) = &mut desk().face {
                f.scale = (w & 0xffff) as f32 / 96.0;
            }
            let r = unsafe { *(l as *const Rect) };
            unsafe { SetWindowPos(h, 0, r.left, r.top, r.wide(), r.high(), 0x14) };
            desk::tell(Event::Ready);
            Some(0)
        }
        0x010 => {
            desk::tell(Event::Dismissed);
            Some(0)
        }
        0x00f => {
            unsafe { ValidateRect(h, std::ptr::null()) };
            if let Some(f) = &mut desk().face {
                f.fresh = true;
            }
            desk::tell(Event::Ready);
            Some(0)
        }
        0x014 => Some(1),
        // Alt+Space.
        0x112 if w & 0xfff0 == 0xf100 && l == 0x20 => {
            menu(h, 0, 0);
            Some(0)
        }
        MENU => {
            menu(h, on_screen().x, on_screen().y);
            Some(0)
        }
        // Without drawing the title bar of old.
        0x086 => Some(unsafe { DefWindowProcW(h, what, w, -1) }),
        _ => None,
    }
}

fn sized(w: i32, h: i32, maximized: bool) {
    let mut d = desk();
    let Some(f) = &mut d.face else { return };
    (f.size, f.maximized, f.fresh) = ((w, h), maximized, true);
    let of = |v: i32| (v as f32 / f.scale).round() as u32;
    let e = Event::Resized { w: of(w), h: of(h), full: true, maximized };
    drop(d);
    desk::tell(e);
}

pub fn title(h: Handle, text: &str) {
    unsafe { SetWindowTextW(h, wide(text).as_ptr()) };
}
