//! The keyboard and the pointer.

use super::api::*;
use super::desk::{self, Face, desk};
use super::keys;
use host::{Button, Cursor, Event, Key, Mods};
use sys::windows::Handle;

fn down(key: i32) -> bool {
    unsafe { GetKeyState(key) < 0 }
}

pub fn mods() -> Mods {
    Mods { ctrl: down(0x11), shift: down(0x10), alt: down(0x12), logo: down(0x5b) || down(0x5c) }
}

/// Say so when what is held changed.
fn follow_mods() -> Mods {
    let (real, still) = (mods(), keys::held_now());
    let mut d = desk();
    let old = Mods { ctrl: d.old.ctrl && (real.ctrl || still.ctrl), alt: d.old.alt && (real.alt || still.alt), logo: d.old.logo && (real.logo || still.logo), shift: false };
    let now = Mods { ctrl: real.ctrl && !old.ctrl, alt: real.alt && !old.alt, logo: real.logo && !old.logo, shift: real.shift };
    d.old = old;
    let before = std::mem::replace(&mut d.mods, now);
    drop(d);
    if before != now {
        desk::tell(Event::Mods(now));
    }
    now
}

/// Keys that are not for writing.
pub fn special(key: u32) -> Option<Key> {
    Some(match key {
        0x08 => Key::Backspace,
        0x09 => Key::Tab,
        0x0d => Key::Enter,
        0x1b => Key::Escape,
        0x21 => Key::PageUp,
        0x22 => Key::PageDown,
        0x23 => Key::End,
        0x24 => Key::Home,
        0x25 => Key::Left,
        0x26 => Key::Up,
        0x27 => Key::Right,
        0x28 => Key::Down,
        0x2e => Key::Delete,
        0x5d => Key::Menu,
        0x70..=0x87 => Key::F((key - 0x6f) as u8),
        _ => return None,
    })
}

/// The Latin letter on a key. Windows calls keys by these in every layout.
pub fn letter(key: u32) -> char {
    let marks = [(0x20, ' '), (0x6a, '*'), (0x6b, '+'), (0x6d, '-'), (0x6e, '.'), (0x6f, '/'), (0xba, ';'), (0xbb, '='), (0xbc, ','), (0xbd, '-'), (0xbe, '.'), (0xbf, '/'), (0xc0, '`'), (0xdb, '['), (0xdc, '\\'), (0xdd, ']'), (0xde, '\'')];
    match key {
        0x30..=0x39 | 0x41..=0x5a => (key as u8 as char).to_ascii_lowercase(),
        0x60..=0x69 => (key as u8 - 0x60 + b'0') as char,
        0xba..=0xe2 => {
            let c = char::from_u32(unsafe { MapVirtualKeyExW(key, 2, GetKeyboardLayout(0)) } & 0xffff).filter(char::is_ascii_graphic);
            c.or_else(|| marks.iter().find(|m| m.0 == key).map(|m| m.1)).unwrap_or('\0')
        }
        _ => marks.iter().find(|m| m.0 == key).map_or('\0', |m| m.1),
    }
}

/// What a key writes, as if none of `without` were held.
fn writes(key: u32, scan: u32, without: &[usize]) -> Option<char> {
    let mut keys = [0u8; 256];
    let mut out = [0u16; 8];
    let n = unsafe {
        GetKeyboardState(keys.as_mut_ptr());
        for k in without {
            keys[*k] = 0;
        }
        // Without touching a dead key that is waiting.
        ToUnicodeEx(key, scan, keys.as_ptr(), out.as_mut_ptr(), 8, 4, GetKeyboardLayout(0))
    };
    if n < 1 {
        return None;
    }
    char::decode_utf16(out[..n as usize].iter().copied()).next()?.ok().filter(|c| !c.is_control())
}

/// The keyboard came.
fn began() {
    let (real, still) = (mods(), keys::held_now());
    let mut d = desk();
    d.old = Mods { ctrl: real.ctrl || still.ctrl, alt: real.alt || still.alt, logo: real.logo || still.logo, shift: false };
    d.began = false;
    drop(d);
    follow_mods();
}

/// The keys that make a shortcut of another, left, right and either.
const BESIDE: [usize; 8] = [0x11, 0xa2, 0xa3, 0x12, 0xa4, 0xa5, 0x5b, 0x5c];

fn pressed(h: Handle, what: u32, w: usize, l: isize, window: bool) -> Option<isize> {
    let (key, scan) = (w as u32, (l >> 16) as u32 & 0xff);
    let (anew, beside) = (l >> 30 & 1 == 0, matches!(key, 0x10..=0x12 | 0x5b | 0x5c | 0xa0..=0xa5));
    {
        let mut d = desk();
        if anew && let Some(p) = keys::part(&mut d.old, key) {
            *p = false;
        }
        d.began |= anew && !beside;
        // The shortcut that opened this is held on.
        if !d.began && !beside {
            return Some(0);
        }
    }
    let held = follow_mods();
    // A way of writing that needs several keys has this one, and looks at it
    // as it is translated.
    if key == 0xe5 {
        unsafe { TranslateMessage(&Message { window: h, what, w, l, ..Message::default() }) };
        return Some(0);
    }
    if matches!(key, 0x10..=0x12 | 0x5b | 0x5c | 0xa0..=0xa5) {
        return (what == 0x104).then_some(0);
    }
    if held.alt && key == 0x73 {
        return None;
    }
    if window && held.alt && key == 0x20 {
        unsafe { PostMessageW(h, 0x112, 0xf100, 0x20) };
        return Some(0);
    }
    if let Some(key) = special(key) {
        desk::tell(Event::Key { key, letter: '\0', mods: held });
        return Some(0);
    }
    let letter = letter(key);
    // Ctrl and Alt together are how some layouts write, as with AltGr.
    let writing = !held.logo && if held.ctrl && held.alt { writes(key, scan, &[]).is_some() } else { !held.ctrl && !held.alt };
    let old = desk().old;
    if writing && (old.ctrl || old.alt || old.logo) {
        if let Some(c) = writes(key, scan, &BESIDE) {
            desk::tell(Event::Key { key: Key::Char(c), letter, mods: held });
        }
        return Some(0);
    }
    if writing {
        desk().letter = letter;
        let m = Message { window: h, what, w, l, ..Message::default() };
        unsafe { TranslateMessage(&m) };
        return Some(0);
    }
    let c = writes(key, scan, &BESIDE).or(Some(letter).filter(|c| *c != '\0'));
    if let Some(c) = c {
        desk::tell(Event::Key { key: Key::Char(c), letter, mods: held });
    }
    Some(0)
}

/// A piece of text, from a key or from whatever else writes.
fn written(unit: u16) {
    let mut d = desk();
    let c = match unit {
        0xd800..=0xdbff => {
            d.half = unit;
            return;
        }
        0xdc00..=0xdfff => char::decode_utf16([std::mem::take(&mut d.half), unit]).next().and_then(Result::ok),
        u => char::from_u32(u as u32),
    };
    let (letter, held) = (std::mem::take(&mut d.letter), d.mods);
    drop(d);
    if let Some(c) = c.filter(|c| !c.is_control()) {
        desk::tell(Event::Key { key: Key::Char(c), letter, mods: Mods { ctrl: false, alt: false, ..held } });
    }
}

/// How far a wheel is turned that has notches, as other systems count it.
const NOTCH: f32 = 15.0;
/// How far a touchpad moves things for what would be one notch.
const GLIDE: f32 = 48.0;

fn turned(w: usize, across: bool) {
    let by = (w >> 16) as i16 as f32 / 120.0;
    let smooth = by.fract() != 0.0;
    let v = by * if smooth { GLIDE } else { NOTCH };
    let mut d = desk();
    // Several at once are one longer one.
    let (dx, dy) = if across { (v, 0.0) } else { (0.0, -v) };
    if let Some(Event::Scroll { dx: x, dy: y, smooth: true }) = d.out.last_mut().filter(|_| smooth) {
        (*x, *y) = (*x + dx, *y + dy);
    } else {
        d.out.push(Event::Scroll { dx, dy, smooth });
    }
    drop(d);
    desk::wake();
}

/// The pointer is at this place of the window, in its pixels.
pub fn moved(h: Handle, x: i32, y: i32, frame: bool) {
    let mut d = desk();
    let Some(f) = &mut d.face else { return };
    let new = !std::mem::replace(&mut f.inside, true);
    let e = Event::Move(x as f32 / f.scale, y as f32 / f.scale);
    drop(d);
    if new {
        // Hear of it when the pointer leaves.
        let mut t = Tracking { size: size_of::<Tracking>() as u32, flags: if frame { 0x12 } else { 2 }, window: h, hover: 0 };
        unsafe { TrackMouseEvent(&mut t) };
    }
    desk::tell(e);
}

pub fn left() {
    if let Some(f) = &mut desk().face {
        f.inside = false;
    }
    desk::tell(Event::Leave);
}

/// A button that went down or up, by its message.
fn button(what: u32, w: usize) -> Option<(Button, bool)> {
    Some(match what {
        0x201 => (Button::Left, true),
        0x202 => (Button::Left, false),
        0x204 => (Button::Right, true),
        0x205 => (Button::Right, false),
        0x207 => (Button::Middle, true),
        0x208 => (Button::Middle, false),
        0x20b | 0x20c => (if w >> 16 == 1 { Button::Back } else { Button::Forward }, what == 0x20b),
        _ => return None,
    })
}

pub fn set_cursor(c: Cursor) {
    let shape = match c {
        Cursor::Arrow => 32512,
        Cursor::Hand => 32649,
        Cursor::Text => 32513,
        Cursor::Grab => 32646,
        Cursor::Cross => 32515,
        Cursor::Across => 32644,
        Cursor::UpDown => 32645,
        Cursor::Falling => 32642,
        Cursor::Rising => 32643,
    };
    unsafe { SetCursor(LoadCursorW(0, shape)) };
}

/// Whether the pointer is over the face now.
pub fn over(f: &Face) -> bool {
    f.inside
}

pub fn message(h: Handle, what: u32, w: usize, l: isize, window: bool) -> Option<isize> {
    let at = ((l & 0xffff) as i16 as i32, (l >> 16) as i16 as i32);
    match what {
        0x100 | 0x104 => pressed(h, what, w, l, window),
        0x101 | 0x105 => {
            follow_mods();
            // Alt alone would look for a menu.
            Some(0)
        }
        0x102 | 0x106 => {
            written(w as u16);
            Some(0)
        }
        0x007 => {
            began();
            None
        }
        0x200 => {
            moved(h, at.0, at.1, false);
            Some(0)
        }
        0x2a3 => {
            left();
            Some(0)
        }
        0x20a | 0x20e => {
            turned(w, what == 0x20e);
            Some(0)
        }
        // Inside the window the pointer looks as the program says.
        0x020 if l & 0xffff == 1 => {
            let c = desk().cursor;
            set_cursor(c);
            Some(1)
        }
        _ => {
            let (b, on) = button(what, w)?;
            // Until it is let go, the pointer stays ours.
            unsafe { if on { SetCapture(h) as i32 } else { ReleaseCapture() } };
            follow_mods();
            desk::tell(if on { Event::Press(b) } else { Event::Release(b) });
            Some(matches!(what, 0x20b | 0x20c) as isize)
        }
    }
}
