//! The panel of the launcher: two windows above everything, one of glass and
//! on it the picture, whose clear parts let clicks through.

use super::api::*;
use super::desk::{self, Face, GLASS_CLASS, PANEL_CLASS, desk};
use super::{drag, glass};
use host::{Event, Part, Place, Shape};
use std::cell::Cell;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use sys::windows::Handle;

const POPUP: u32 = 0x8000_0000;
const TOPMOST: u32 = 0x8;
/// Not among the windows of the taskbar.
const TOOL: u32 = 0x80;
const LAYERED: u32 = 0x8_0000;
/// Made of what the compositor draws, without a picture of its own.
const NO_PICTURE: u32 = 0x20_0000;
const NEVER_ACTIVE: u32 = 0x0800_0000;
const CLICKS_PASS: u32 = 0x20;

/// Bring it up, empty until its first picture. Only on the windows' thread.
pub fn open((w, h): (u32, u32), full: Shape, place: Place) -> bool {
    let (work, scale) = screen();
    let px = |v: f32| (v * scale).round() as i32;
    let size = (px(w as f32), px(h as f32));
    // Where the glass goes, and the surface around it from there.
    let across = match place.x {
        x if x < 0 => work.left + px(place.gap),
        0 => work.left + (work.wide() - px(full.w)) / 2,
        _ => work.right - px(place.gap + full.w),
    };
    let down = match place.y {
        y if y < 0 => work.top + px(place.gap),
        0 => work.top + (work.high() - px(full.h)) / 2,
        1 => work.bottom - px(place.gap + full.h),
        // High enough that the eye finds it, with room below to grow.
        _ => work.top + ((work.high() as f32 * 0.18) as i32).min(work.high() - px(full.h + 40.0)).max(0),
    };
    let at = (across - px(full.x), down - px(full.y));
    let r = Rect { left: at.0, top: at.1, right: at.0 + size.0, bottom: at.1 + size.1 };
    let below = below(r);
    let h = desk::window(PANEL_CLASS, "Zeph", TOPMOST | TOOL | LAYERED, POPUP, r, below);
    if h == 0 {
        return false;
    }
    plain(h);
    desk().face = Some(Face { h, glass: below, window: false, scale, at, size, fresh: true, shapes: Vec::new(), inside: false, min: (0, 0), maximize: Shape::default(), maximized: false });
    OPENED.set(Some(Instant::now()));
    unsafe {
        ShowWindow(h, 5);
        to_front(h);
    }
    true
}

pub fn close() {
    let Some(f) = desk().face.take() else { return };
    unsafe {
        ShowWindow(f.glass, 0);
        DestroyWindow(f.h);
    }
}

/// Out of sight, but still there.
pub fn vanish(h: Handle) {
    let glass = desk().face.as_ref().map_or(0, |f| f.glass);
    unsafe {
        GLAZED.set(ShowWindow(glass, 0) != 0);
        ShowWindow(h, 0);
    }
}

pub fn back(h: Handle) {
    OPENED.set(Some(Instant::now()));
    let glass = desk().face.as_ref().map_or(0, |f| f.glass);
    unsafe {
        if GLAZED.get() {
            ShowWindow(glass, 8);
        }
        ShowWindow(h, 5);
        to_front(h);
    }
}

/// The window of glass is kept for the next time.
fn below(r: Rect) -> Handle {
    thread_local! {
        static KEPT: Cell<Handle> = const { Cell::new(0) };
    }
    let old = KEPT.get();
    if old != 0 {
        unsafe { SetWindowPos(old, -1, r.left, r.top, r.wide(), r.high(), 0x10) };
        return old;
    }
    let h = desk::window(GLASS_CLASS, "", TOPMOST | TOOL | NO_PICTURE | NEVER_ACTIVE | CLICKS_PASS, POPUP, r, 0);
    plain(h);
    KEPT.set(h);
    h
}

/// Without the shadow, the corners and the movement windows usually get.
fn plain(h: Handle) {
    let (on, square) = (1u32, 1u32);
    unsafe {
        DwmSetWindowAttribute(h, 3, &on, 4);
        DwmSetWindowAttribute(h, 33, &square, 4);
    }
}

/// Glass at these places, or none at all.
pub fn glaze(shapes: &[Shape], on: bool) {
    let Some((h, scale)) = desk().face.as_ref().map(|f| (f.glass, f.scale)) else { return };
    if on {
        glass::place(h, shapes, scale);
    }
    if on != (unsafe { IsWindowVisible(h) } != 0) {
        unsafe { ShowWindow(h, if on { 8 } else { 0 }) };
    }
}

/// The part of the screen for windows where the pointer is, and its scale.
pub fn screen() -> (Rect, f32) {
    let mut p = Point::default();
    unsafe {
        GetCursorPos(&mut p);
        of_monitor(MonitorFromPoint(p, 1))
    }
}

pub fn of_monitor(m: Handle) -> (Rect, f32) {
    let mut about = Monitor { size: size_of::<Monitor>() as u32, ..Monitor::default() };
    let (mut x, mut y) = (96, 96);
    unsafe {
        GetMonitorInfoW(m, &mut about);
        GetDpiForMonitor(m, 0, &mut x, &mut y);
    }
    (about.work, x as f32 / 96.0)
}

/// Asks for the keyboard again, by a timer of the window.
pub const AGAIN: usize = 1;
/// How long whoever had the keyboard before may still take it back: a menu
/// that closes by itself hands it to the window it was over.
const SETTLES: Duration = Duration::from_millis(250);

thread_local! {
    /// How often to ask still.
    static TRIES: Cell<u32> = const { Cell::new(0) };
    static OPENED: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Whether there was glass as it was hidden.
    static GLAZED: Cell<bool> = const { Cell::new(false) };
}

/// Take the keyboard, and don't give up at once: Windows may say no for a
/// moment, and without it nothing that is typed would arrive.
pub fn to_front(h: Handle) {
    TRIES.set(25);
    if !take(h, false) {
        unsafe { SetTimer(h, AGAIN, 20, 0) };
    }
}

pub fn again(h: Handle) {
    let left = TRIES.get();
    TRIES.set(left.saturating_sub(1));
    if left == 0 || take(h, left < 23) {
        unsafe { KillTimer(h, AGAIN) };
    }
}

/// Windows only lets the program have the keyboard that was used last, so this
/// one is used a little: a movement of the mouse by nothing. If that is not
/// enough, it asks as if it were a part of the program that has it.
fn take(h: Handle, as_other: bool) -> bool {
    unsafe {
        if SetForegroundWindow(h) == 0 || GetForegroundWindow() != h {
            SendInput(1, &Input::default(), size_of::<Input>() as i32);
            SetForegroundWindow(h);
        }
        let front = GetForegroundWindow();
        if as_other && front != h && front != 0 && IsHungAppWindow(front) == 0 {
            let (me, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(front, null_mut()));
            if AttachThreadInput(me, other, 1) != 0 {
                SetForegroundWindow(h);
                AttachThreadInput(me, other, 0);
            }
        }
        SetFocus(h);
        GetForegroundWindow() == h
    }
}

/// Whether a place in the window, in its pixels, is on the glass.
fn on_glass(x: f32, y: f32) -> bool {
    desk().face.as_ref().is_some_and(|f| f.shapes.iter().any(|s| (s.x..s.x + s.w).contains(&(x / f.scale)) && (s.y..s.y + s.h).contains(&(y / f.scale))))
}

pub fn under_pointer() -> bool {
    let mut p = Point::default();
    unsafe { GetCursorPos(&mut p) };
    let Some(at) = desk().face.as_ref().map(|f| f.at) else { return false };
    on_glass((p.x - at.0) as f32, (p.y - at.1) as f32)
}

/// What only the panel does with a message.
pub fn message(h: Handle, what: u32, w: usize, l: isize) -> Option<isize> {
    match what {
        // Another window got the keyboard.
        0x0006 if w & 0xffff == 0 => {
            if OPENED.get().is_some_and(|t| t.elapsed() < SETTLES) {
                unsafe { SetTimer(h, AGAIN, 20, 0) };
            } else {
                desk::tell(Event::Dismissed);
            }
            Some(0)
        }
        drag::BEGIN => {
            drag::begin(h);
            Some(0)
        }
        0x0113 if w == drag::LOOK => {
            drag::look(h);
            Some(0)
        }
        // A click on its shadow is one beside it.
        0x0201 | 0x0204 | 0x0207 => {
            (!on_glass((l & 0xffff) as i16 as f32, (l >> 16) as i16 as f32)).then(|| {
                desk::tell(Event::Dismissed);
                0
            })
        }
        // Moved to a screen of another scale, or that scale was changed.
        0x02e0 => {
            let scale = (w & 0xffff) as f32 / 96.0;
            let r = unsafe { *(l as *const Rect) };
            if let Some(f) = &mut desk().face {
                (f.scale, f.at, f.size, f.fresh) = (scale, (r.left, r.top), (r.wide(), r.high()), true);
            }
            unsafe { SetWindowPos(h, 0, r.left, r.top, r.wide(), r.high(), 0x14) };
            desk::tell(Event::Ready);
            Some(0)
        }
        _ => None,
    }
}

/// Put the new parts of a picture on it.
pub fn present(dc: Handle, parts: &[Part]) {
    let Some((h, at, size)) = desk().face.as_ref().map(|f| (f.h, f.at, f.size)) else { return };
    // One around all of them, so that they show at the same time.
    let Some(part) = parts.iter().map(|p| Rect { left: p[0], top: p[1], right: p[2], bottom: p[3] }).reduce(|a, b| Rect { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }) else { return };
    let (at, large, from) = (Point { x: at.0, y: at.1 }, Point { x: size.0, y: size.1 }, Point::default());
    // The clearness of every pixel is its own, already multiplied in.
    let blend = 0x01ff_0000u32;
    let mut how = Layer { size: size_of::<Layer>() as u32, screen: 0, to: &at, large: &large, from: dc, at: &from, key: 0, blend: &blend, flags: 2, part: &part };
    unsafe {
        if UpdateLayeredWindowIndirect(h, &how) == 0 {
            how.part = null();
            UpdateLayeredWindowIndirect(h, &how);
        }
    }
}
