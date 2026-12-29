//! Picking a colour from the screen: a picture of all screens is laid over
//! them, with a round glass at the pointer. Esc or a right click calls it off.

use crate::windows::client::{Picture, api::*};
use host::system::Outcome;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use sys::windows::{Handle, wide};

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn BeginPaint(h: Handle, p: *mut Painting) -> Handle;
    fn EndPaint(h: Handle, p: *const Painting) -> i32;
    fn InvalidateRect(h: Handle, r: *const Rect, erase: i32) -> i32;
    fn PostQuitMessage(code: i32);
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn DrawTextW(dc: Handle, t: *const u16, n: i32, r: *mut Rect, how: u32) -> i32;
}

#[link(name = "gdi32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateFontW(h: i32, w: i32, e: i32, o: i32, weight: i32, i: u32, u: u32, s: u32, set: u32, out: u32, clip: u32, quality: u32, family: u32, face: *const u16) -> Handle;
    fn SetTextColor(dc: Handle, c: u32) -> u32;
    fn SetBkMode(dc: Handle, how: i32) -> i32;
}

#[repr(C)]
#[derive(Default)]
struct Painting {
    dc: Handle,
    erase: i32,
    part: Rect,
    rest: [i32; 10],
}

struct Pick {
    /// All screens as they were.
    screen: Picture,
    /// What is under the glass, put together before it is shown.
    glass: Picture,
    /// Where the screens begin; one on the left lies below nought.
    from: Point,
    at: Point,
    font: Handle,
    /// How many times larger than on an ordinary screen things are.
    scale: f32,
    found: Option<u32>,
}

thread_local! {
    static NOW: RefCell<Option<Pick>> = const { RefCell::new(None) };
}

/// Pixels of the screen from the middle of the glass to its edge.
const REACH: i32 = 7;
/// The size of one of them, and of the space around the glass.
const CELL: f32 = 10.0;
const EDGE: f32 = 4.0;
const LABEL: f32 = 34.0;

impl Pick {
    fn color(&mut self, x: i32, y: i32) -> u32 {
        let (w, h) = self.screen.size;
        if x < 0 || y < 0 || x >= w || y >= h { 0 } else { self.screen.pixels()[(y * w + x) as usize] & 0xff_ffff }
    }

    /// Where the glass is, with the pointer in its middle.
    fn place(&self) -> Rect {
        let (w, h) = self.glass.size;
        let (left, top) = (self.at.x - w / 2, self.at.y - w / 2);
        // The label goes above the glass where the screen ends.
        let top = if top + h > self.screen.size.1 { self.at.y + w / 2 - h } else { top };
        Rect { left, top, right: left + w, bottom: top + h }
    }

    fn above(&self) -> bool {
        self.place().top != self.at.y - self.glass.size.0 / 2
    }

    fn draw(&mut self) {
        let (at, above, k) = (self.at, self.above(), self.scale);
        let r = self.place();
        let (w, h) = self.glass.size;
        let here = self.color(at.x, at.y);
        let label = (LABEL * k) as i32;
        let round = w as f32 / 2.0;
        let middle = (round, if above { label as f32 + round } else { round });
        // A dark pill for the text, as wide as it needs.
        let pill = (84.0 * k, 26.0 * k, if above { 13.0 * k } else { h as f32 - 13.0 * k });
        let mut px = Vec::with_capacity((w * h) as usize);
        let mix = |a: u32, b: u32, t: f32| {
            let one = |s: u32| ((a >> s & 0xff) as f32 * (1.0 - t) + (b >> s & 0xff) as f32 * t).round() as u32;
            one(16) << 16 | one(8) << 8 | one(0)
        };
        let light = (here >> 16 & 0xff) * 3 + (here >> 8 & 0xff) * 6 + (here & 0xff) > 1280;
        for y in 0..h {
            for x in 0..w {
                let mut c = self.color(r.left + x, r.top + y);
                let (dx, dy) = (x as f32 + 0.5 - middle.0, y as f32 + 0.5 - middle.1);
                let far = dx.hypot(dy);
                let inside = |edge: f32| (edge - far + 0.5).clamp(0.0, 1.0);
                let edge = round - EDGE * k;
                if far < round {
                    // A soft shadow, the ring in the colour itself, and a line on each side of it.
                    c = mix(c, 0, 0.35 * inside(round - 1.0) * ((round - far) / (EDGE * k)).clamp(0.0, 1.0));
                    c = mix(c, 0xff_ffff, inside(edge));
                    c = mix(c, here, inside(edge - 1.5 * k));
                    c = mix(c, 0xff_ffff, inside(edge - 8.0 * k));
                    let cell = CELL * k;
                    let (cx, cy) = ((dx / cell).round() as i32, (dy / cell).round() as i32);
                    let mut under = self.color(at.x + cx, at.y + cy);
                    let (ox, oy) = ((dx - cx as f32 * cell).abs(), (dy - cy as f32 * cell).abs());
                    if ox.max(oy) > cell / 2.0 - k {
                        under = if cx == 0 && cy == 0 { if light { 0 } else { 0xff_ffff } } else { mix(under, 0x80_8080, 0.22) };
                    }
                    c = mix(c, under, inside(edge - 9.5 * k));
                }
                let (px_, py) = ((dx.abs() - pill.0 / 2.0 + pill.1 / 2.0).max(0.0), y as f32 + 0.5 - pill.2);
                c = mix(c, 0x1e_1f24, (pill.1 / 2.0 - px_.hypot(py) + 0.5).clamp(0.0, 1.0));
                px.push(c | 0xff00_0000);
            }
        }
        self.glass.pixels().copy_from_slice(&px);
        unsafe {
            let before = SelectObject(self.glass.dc, self.font);
            SetTextColor(self.glass.dc, 0xf6f2f0);
            SetBkMode(self.glass.dc, 1);
            let mut t = wide(&format!("#{here:06X}"));
            let mut r = Rect { left: 0, right: w, top: (pill.2 - pill.1 / 2.0) as i32, bottom: (pill.2 + pill.1 / 2.0) as i32 };
            // In the middle both ways, on one line.
            DrawTextW(self.glass.dc, t.as_mut_ptr(), -1, &mut r, 0x25);
            SelectObject(self.glass.dc, before);
        }
    }

    fn paint(&mut self, dc: Handle, part: Rect) {
        self.draw();
        let r = self.place();
        let (w, h) = self.glass.size;
        unsafe {
            // The rest goes around the glass, so that it never flickers.
            let (sw, sh) = self.screen.size;
            let copy = |x: i32, y: i32, right: i32, bottom: i32| {
                let (x, y, right, bottom) = (x.max(part.left).max(0), y.max(part.top).max(0), right.min(part.right).min(sw), bottom.min(part.bottom).min(sh));
                if right > x && bottom > y {
                    BitBlt(dc, x, y, right - x, bottom - y, self.screen.dc, x, y, 0xcc_0020);
                }
            };
            copy(0, 0, sw, r.top);
            copy(0, r.bottom, sw, sh);
            copy(0, r.top, r.left, r.bottom);
            copy(r.right, r.top, sw, r.bottom);
            BitBlt(dc, r.left, r.top, w, h, self.glass.dc, 0, 0, 0xcc_0020);
        }
    }
}

unsafe extern "system" fn procedure(h: Handle, what: u32, w: usize, l: isize) -> isize {
    NOW.with(|n| {
        // Some messages come while another one is being answered.
        let Ok(mut n) = n.try_borrow_mut() else { return None };
        let p = n.as_mut()?;
        let point = Point { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
        match what {
            // Paint.
            0x0f => unsafe {
                let mut s = Painting::default();
                let dc = BeginPaint(h, &mut s);
                p.paint(dc, s.part);
                EndPaint(h, &s);
            },
            // Nothing is wiped first.
            0x14 => return Some(1),
            // The pointer moved.
            0x200 if point != p.at => {
                let old = p.place();
                p.at = point;
                let new = p.place();
                unsafe {
                    InvalidateRect(h, &old, 0);
                    InvalidateRect(h, &new, 0);
                }
            }
            // Let go rather than pressed, so that nothing below hears of it.
            0x202 => {
                p.found = Some(p.color(point.x, point.y));
                unsafe { PostQuitMessage(0) };
            }
            0x205 => unsafe { PostQuitMessage(0) },
            // Keys: Esc, Enter and Space, and the arrows for one pixel at a time.
            0x100 => {
                let by = match w {
                    0x1b => {
                        unsafe { PostQuitMessage(0) };
                        return Some(0);
                    }
                    0x0d | 0x20 => {
                        p.found = Some(p.color(p.at.x, p.at.y));
                        unsafe { PostQuitMessage(0) };
                        return Some(0);
                    }
                    0x25 => (-1, 0),
                    0x26 => (0, -1),
                    0x27 => (1, 0),
                    0x28 => (0, 1),
                    _ => return Some(0),
                };
                unsafe { SetCursorPos(p.from.x + p.at.x + by.0, p.from.y + p.at.y + by.1) };
            }
            // The glass is the pointer.
            0x20 => {
                unsafe { SetCursor(0) };
                return Some(1);
            }
            // Something else came to the front.
            0x06 if w & 0xffff == 0 => unsafe { PostQuitMessage(0) },
            _ => return None,
        }
        Some(0)
    })
    .unwrap_or_else(|| unsafe { DefWindowProcW(h, what, w, l) })
}

/// Let a colour be picked anywhere. `None` when it was called off.
pub fn pick() -> Outcome<Option<u32>> {
    let class = wide("Zeph.Picker");
    let (x, y, w, h) = unsafe { (GetSystemMetrics(76), GetSystemMetrics(77), GetSystemMetrics(78), GetSystemMetrics(79)) };
    let mut at = Point::default();
    unsafe { GetCursorPos(&mut at) };
    let (mut dpi, mut same) = (96, 96);
    unsafe { GetDpiForMonitor(MonitorFromPoint(at, 2), 0, &mut dpi, &mut same) };
    let scale = dpi as f32 / 96.0;
    let size = ((REACH as f32 * 2.0 + 1.0) * CELL + 2.0 * EDGE + 8.0) * scale;
    let (Some(screen), Some(glass)) = (Picture::new((w, h)), Picture::new((size as i32, (size + LABEL * scale) as i32))) else { return Err("the screen could not be read".into()) };
    unsafe {
        let dc = GetDC(0);
        let ok = BitBlt(screen.dc, 0, 0, w, h, dc, x, y, 0x40cc_0020);
        ReleaseDC(0, dc);
        GdiFlush();
        if ok == 0 {
            return Err("the screen could not be read".into());
        }
        let font = CreateFontW((-13.0 * scale) as i32, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 4, 0, wide("Segoe UI").as_ptr());
        let from = Point { x, y };
        NOW.set(Some(Pick { screen, glass, from, at: Point { x: at.x - x, y: at.y - y }, font, scale, found: None }));
        let c = Class { size: size_of::<Class>() as u32, style: 0, procedure, extra: [0; 2], program: program(), icon: 0, cursor: 0, back: 0, menu: null(), name: class.as_ptr(), small_icon: 0 };
        // Asked for again, it is there already.
        RegisterClassExW(&c);
        // Above everything, and not in the taskbar.
        let window = CreateWindowExW(0x88, class.as_ptr(), class.as_ptr(), 0x8000_0000, x, y, w, h, 0, 0, program(), null_mut());
        if window != 0 {
            // Windows fades new ones in, which would show as a flash.
            DwmSetWindowAttribute(window, 3, &1, 4);
            ShowWindow(window, 5);
            SetForegroundWindow(window);
            let mut m = Message::default();
            while GetMessageW(&mut m, 0, 0, 0) > 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        let found = NOW.take().and_then(|p| p.found);
        if window != 0 {
            DestroyWindow(window);
        }
        DeleteObject(font);
        if window == 0 { Err("no window could be opened over the screen".into()) } else { Ok(found) }
    }
}
