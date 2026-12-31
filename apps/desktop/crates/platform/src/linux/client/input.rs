//! The keyboard and the pointer.

use super::{Client, Is};
use crate::linux::keys::{self, Keymap};
use crate::linux::wire::Args;
use host::{Button, Cursor, Event, Key};
use sys::Map;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

impl Client {
    pub(super) fn capabilities(&mut self, caps: u32) {
        let seat = self.g.seat;
        if caps & 1 != 0 && self.pointer == 0 {
            self.pointer = self.new(Is::Pointer);
            let p = self.pointer;
            self.w.req(seat, 0).u(p);
            if self.g.cursors != 0 {
                self.cursor_device = self.new(Is::Dead);
                let (m, d) = (self.g.cursors, self.cursor_device);
                self.w.req(m, 1).u(d).u(p);
            }
        }
        if caps & 2 != 0 && self.keyboard == 0 {
            self.keyboard = self.new(Is::Keyboard);
            let k = self.keyboard;
            self.w.req(seat, 1).u(k);
        }
    }

    pub(super) fn keyboard_event(&mut self, op: u16, mut a: Args) {
        match op {
            0 => {
                let (format, size) = (a.u(), a.u() as usize);
                let Some(fd) = self.w.fds.pop_front() else { return };
                if format == 1 {
                    if let Ok(m) = Map::fd(fd.as_raw_fd(), size, false) {
                        self.map = Keymap::parse(&String::from_utf8_lossy(&m));
                    }
                }
            }
            1 => {
                a.u();
                if let Some(p) = self.panel.as_mut().filter(|p| p.surface == a.u()) {
                    p.focused = true;
                }
            }
            2 => {
                self.held = None;
                a.u();
                if let Some(p) = self.panel.as_mut().filter(|p| p.surface == a.u() && p.focused) {
                    p.focused = false;
                    // A window of its own stays when another gets the keyboard.
                    if self.window.is_none() {
                        self.out.push(Event::Dismissed);
                    }
                }
            }
            3 => {
                self.serial = a.u();
                a.u();
                let (code, down) = (a.u() + 8, a.u() == 1);
                if down {
                    self.press(code);
                    let wait = Duration::from_millis(self.repeat.1 as u64);
                    self.held = (self.repeat.0 > 0 && self.map.repeats(code) && self.map.press(code, self.state).0 != Key::Other).then(|| (code, Instant::now() + wait));
                } else if self.held.is_some_and(|h| h.0 == code) {
                    self.held = None;
                }
            }
            4 => {
                a.u();
                let before = self.state.mods();
                self.state.mods = a.u() | a.u() | a.u();
                self.state.group = a.u();
                if self.state.mods() != before {
                    self.out.push(Event::Mods(self.state.mods()));
                }
            }
            5 => self.repeat = (a.u(), a.u()),
            _ => {}
        }
    }

    pub(super) fn press(&mut self, code: u32) {
        let (mut key, letter, dead) = self.map.press(code, self.state);
        if let Key::Char(c) = key {
            if dead {
                self.dead = Some(c);
                return;
            }
            if let Some(d) = self.dead.take() {
                key = Key::Char(keys::compose(d, c).unwrap_or(c));
            }
        }
        if key != Key::Other {
            self.out.push(Event::Key { key, letter, mods: self.state.mods() });
        }
    }

    pub(super) fn pointer_event(&mut self, op: u16, mut a: Args) {
        let ours = self.panel.as_ref().map_or(0, |p| p.surface);
        match op {
            0 => {
                self.enter_serial = a.u();
                self.over = a.u();
                let (x, y) = (a.fixed(), a.fixed());
                self.set_cursor();
                if self.over == ours {
                    self.out.push(Event::Move(x, y));
                }
            }
            1 => {
                self.over = 0;
                self.out.push(Event::Leave);
            }
            2 if self.over == ours => {
                a.u();
                let e = Event::Move(a.fixed(), a.fixed());
                // Only the latest position matters.
                if let Some(l @ Event::Move(..)) = self.out.last_mut() {
                    *l = e;
                } else {
                    self.out.push(e);
                }
            }
            3 => {
                self.serial = a.u();
                a.u();
                let (b, down) = (a.u(), a.u() == 1);
                if down {
                    self.press_serial = self.serial;
                }
                if self.over != ours {
                    if down {
                        self.out.push(Event::Dismissed);
                    }
                    return;
                }
                let b = match b {
                    0x110 => Button::Left,
                    0x111 => Button::Right,
                    0x112 => Button::Middle,
                    0x114 | 0x115 => Button::Forward,
                    _ => Button::Back,
                };
                self.out.push(if down { Event::Press(b) } else { Event::Release(b) });
            }
            4 => {
                a.u();
                let (axis, v) = (a.u(), a.fixed());
                if axis == 0 { self.scroll.1 += v } else { self.scroll.0 += v }
            }
            6 => self.scroll.2 = a.u() != 0,
            5 => {
                let (dx, dy, smooth) = std::mem::take(&mut self.scroll);
                if dx != 0.0 || dy != 0.0 {
                    self.out.push(Event::Scroll { dx, dy, smooth });
                }
            }
            _ => {}
        }
    }

    pub(super) fn set_cursor(&mut self) {
        if self.cursor_device == 0 {
            return;
        }
        let shape = match self.cursor {
            Cursor::Arrow => 1,
            Cursor::Hand => 4,
            Cursor::Text => 9,
            Cursor::Grab => 17,
            Cursor::Cross => 8,
            Cursor::Across => 26,
            Cursor::UpDown => 27,
            Cursor::Rising => 28,
            Cursor::Falling => 29,
        };
        let (d, s) = (self.cursor_device, self.enter_serial);
        self.w.req(d, 1).u(s).u(shape);
    }
}
