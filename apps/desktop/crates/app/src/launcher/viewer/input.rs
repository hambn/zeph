//! What keys, the wheel and the pointer do to what is looked at closely.

use super::{Grip, Kind, Look, ROOM, viewable};
use crate::launcher::{App, Hit, view};
use host::{Key, Mods};

/// How far a film goes back or on with a key, in seconds.
const LEAP: f64 = 5.0;
/// How far beside its line a film can be sought.
pub const TRACK: f32 = 8.0;
/// How far the wheel goes on beyond the end of a page before it turns.
const BEYOND: f32 = 120.0;

impl App {
    /// With the large view open, keys are for that. Says whether that is all.
    pub(crate) fn viewer_key(&mut self, key: Key, letter: char, m: Mods) -> bool {
        let Some(v) = &mut self.viewer else { return false };
        let pages = v.kind == Kind::Pages;
        let far = view::ROOM.h * 0.85;
        match key {
            Key::Escape => self.viewer_does(Look::Close),
            Key::Enter if m.shift => self.viewer_does(Look::Close),
            Key::Enter | Key::Delete | Key::F(_) | Key::Menu => return false,
            _ if m.ctrl || m.alt => match (key, letter) {
                (_, '+' | '=') => self.viewer_does(Look::Zoom(1.4)),
                (_, '-') => self.viewer_does(Look::Zoom(1.0 / 1.4)),
                (_, '0') => self.viewer_does(Look::Fit),
                _ => return false,
            },
            Key::Char('+' | '=') => self.viewer_does(Look::Zoom(1.4)),
            Key::Char('-') => self.viewer_does(Look::Zoom(1.0 / 1.4)),
            Key::Char('0') => self.viewer_does(Look::Fit),
            Key::Char(' ') if v.about.as_ref().is_some_and(|a| a.film) => self.viewer_does(Look::Play),
            Key::Char(' ') if pages => self.scroll_viewer(if m.shift { -far } else { far }, false),
            Key::Char(' ') => self.viewer_does(Look::Close),
            Key::Up => self.next_viewed(-1),
            Key::Down => self.next_viewed(1),
            Key::Left | Key::Right if v.about.as_ref().is_some_and(|a| a.length > 0.0) => {
                let to = v.at + if key == Key::Right { LEAP } else { -LEAP };
                self.seek_to(to);
            }
            Key::Left if pages => self.viewer_does(Look::Page(-1)),
            Key::Right if pages => self.viewer_does(Look::Page(1)),
            Key::Left => v.move_by(-ROOM.w * 0.25, 0.0, false),
            Key::Right => v.move_by(ROOM.w * 0.25, 0.0, false),
            Key::PageUp => self.scroll_viewer(-far, false),
            Key::PageDown => self.scroll_viewer(far, false),
            Key::Home => _ = v.turn_to(0, false),
            Key::End => _ = v.turn_to(v.pages() - 1, false),
            Key::Tab => {}
            // Something else is looked for.
            _ => {
                self.viewer_does(Look::Close);
                return false;
            }
        }
        true
    }

    /// The next file above or below that can be looked at.
    fn next_viewed(&mut self, by: isize) {
        let inside = self.browser.as_ref().filter(|b| b.focus).map(|b| (b.at, b.items.len()));
        let (from, n) = inside.unwrap_or((self.list.sel, self.list.rows.len()));
        let mut i = from;
        while let Some(k) = i.checked_add_signed(by).filter(|k| *k < n) {
            i = k;
            let path = match (&self.browser, inside) {
                (Some(b), Some(_)) => viewable(&b.items[i]),
                _ => self.row_viewed(i),
            };
            if path.is_none() {
                continue;
            }
            match &mut self.browser {
                Some(b) if inside.is_some() => {
                    b.at = i;
                    view::show_inside(b);
                    self.describe();
                }
                _ => self.select(i),
            }
            return;
        }
    }

    fn seek_to(&mut self, to: f64) {
        let Some(v) = &mut self.viewer else { return };
        let long = v.about.as_ref().map_or(0.0, |a| a.length);
        v.at = to.clamp(0.0, long);
        if let Some(s) = &v.show {
            s.seek(v.at);
        }
        self.dirty = true;
    }

    /// To where the pointer is on the line of a film.
    pub(crate) fn seek_viewer(&mut self) {
        let Some((x, _)) = self.pointer.at else { return };
        let Some(r) = self.pointer.hits.iter().rev().find(|h| h.1 == Hit::Track).map(|h| h.0) else { return };
        let long = self.viewer.as_ref().and_then(|v| v.about.as_ref()).map_or(0.0, |a| a.length);
        let r = r.inset(TRACK);
        self.seek_to(((x - r.x) / r.w).clamp(0.0, 1.0) as f64 * long);
    }

    /// Up or down, and to the next page at the end of this one.
    fn scroll_viewer(&mut self, dy: f32, smooth: bool) {
        let Some(v) = &mut self.viewer else { return };
        self.dirty = true;
        let all = v.places().0;
        let left = if dy > 0.0 { all.bottom() - ROOM.bottom() } else { ROOM.y - all.y };
        if left > 1.0 {
            v.beyond = 0.0;
            return v.move_by(0.0, dy, smooth);
        }
        v.beyond = if v.beyond * dy < 0.0 { dy } else { v.beyond + dy };
        if !smooth || v.beyond.abs() > BEYOND {
            let to = v.page.checked_add_signed(dy.signum() as isize);
            if to.is_some_and(|p| v.turn_to(p, dy < 0.0)) {
                v.beyond = 0.0;
            }
        }
    }

    /// Says whether the wheel was meant for a picture.
    pub(crate) fn wheel_viewer(&mut self, at: (f32, f32), dy: f32, smooth: bool) -> bool {
        let large = self.looks_closely();
        if !large && self.pointer.hit() != Some(Hit::Photo) {
            return false;
        }
        let ctrl = self.mods.ctrl;
        if !large {
            // Beside the list, and with nothing to look at closely, only
            // coming closer means anything.
            let Some(p) = self.viewed() else { return false };
            if self.viewer.is_none() && dy >= 0.0 {
                return true;
            }
            self.view(p);
        }
        let Some(v) = &mut self.viewer else { return false };
        self.dirty = true;
        if large && v.kind == Kind::Pages && !ctrl {
            self.scroll_viewer(dy * if smooth { 1.0 } else { 6.0 }, smooth);
        } else {
            v.zoom_at((-dy * if smooth { 0.01 } else { 0.022 }).exp(), Some(at));
        }
        true
    }

    // ---- the pointer ---------------------------------------------------------

    /// Hold it to move it about, if there is more than what is seen.
    pub(crate) fn grips_viewer(&mut self, twice: bool) -> bool {
        let Some(from) = self.pointer.at else { return false };
        let Some(v) = self.viewer.as_mut().filter(|v| v.close_up()) else { return false };
        v.grip = Some(Grip { from, last: from, moved: false, twice });
        true
    }

    pub(crate) fn moves_viewer(&mut self, x: f32, y: f32) -> bool {
        if self.pointer.pressed == Some(Hit::Track) {
            self.pointer.at = Some((x, y));
            self.seek_viewer();
            return true;
        }
        let Some(v) = &mut self.viewer else { return false };
        let Some(g) = &mut v.grip else { return false };
        g.moved |= (x - g.from.0).hypot(y - g.from.1) > 4.0;
        if g.moved {
            let (dx, dy) = (g.last.0 - x, g.last.1 - y);
            g.last = (x, y);
            v.move_by(dx, dy, true);
            self.dirty = true;
        }
        true
    }

    /// Let it go. Gives whether it was the second click, if it was one.
    pub(crate) fn let_viewer_go(&mut self) -> Option<bool> {
        let g = self.viewer.as_mut()?.grip.take()?;
        (!g.moved).then_some(g.twice)
    }

    pub(crate) fn click_viewer(&mut self, twice: bool) {
        let film = self.viewer.as_ref().and_then(|v| v.about.as_ref()).is_some_and(|a| a.film);
        if !self.looks_closely() {
            if let Some(p) = self.viewed() {
                self.look_at(p);
            }
        } else if film {
            self.viewer_does(Look::Play);
        } else if twice {
            self.viewer_does(Look::Fit);
        }
    }
}
