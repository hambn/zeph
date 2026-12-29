//! What the pointer does.

use super::{CMDS, ControlApp, FIND, MENU_ROWS};
use super::parts::{Do, Drag, Hit, Menu, Wish};
use crate::prefs;
use host::Cursor;
use paint::canvas::Rect;
use std::time::{Duration, Instant};

impl ControlApp {
    pub(super) fn hit(&self) -> Option<&(Rect, Rect, Hit)> {
        let (x, y) = self.mouse?;
        self.hits.iter().rev().find(|(r, view, _)| r.contains(x, y) && view.contains(x, y))
    }

    pub(super) fn press(&mut self, hit: Hit, from: Rect) {
        if !matches!(hit, Hit::Do(Do::Record(_)) | Hit::Grip | Hit::Edge(_) | Hit::Minimize | Hit::Maximize | Hit::Solid | Hit::Bar(_)) {
            self.record = None;
        }
        match &hit {
            Hit::Text(_) | Hit::Find | Hit::Solid | Hit::Edge(_) | Hit::Minimize | Hit::Maximize | Hit::Away | Hit::Clip(_) | Hit::Bar(_) => {}
            _ => self.settle(),
        }
        match hit {
            Hit::Solid => {
                if self.menu.is_none() {
                    self.settle();
                }
            }
            // Twice on the top fills the screen, and twice again goes back.
            Hit::Grip => {
                if self.gripped.take().is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
                    self.want_window = Some(Wish::Maximize(!self.maximized));
                } else {
                    self.gripped = Some(Instant::now());
                    self.want_window = Some(Wish::Carry);
                }
            }
            Hit::Edge(e) => self.want_window = Some(Wish::Stretch(e)),
            Hit::Minimize => self.want_window = Some(Wish::Minimize),
            Hit::Maximize => self.want_window = Some(Wish::Maximize(!self.maximized)),
            Hit::Close => self.want_close = true,
            Hit::Find => self.edit(FIND),
            Hit::Page(n) => self.go(n),
            Hit::Found(f) => self.open_found(f),
            Hit::Clear => {
                self.end_search();
                self.edit(FIND);
            }
            Hit::Switch(k) => self.switch(&k),
            Hit::Pick(k) => {
                if let Some(p) = prefs::pref(k) {
                    self.from = from;
                    let now = prefs::get(&self.set, k);
                    let at = prefs::choices(p).iter().position(|v| *v == now).unwrap_or(0);
                    self.first = at.saturating_sub(MENU_ROWS / 2);
                    self.menu = Some(Menu::Pick(p, at));
                }
            }
            Hit::Set(k, v) => self.put(k, Some(&v)),
            Hit::Part(k, n) => self.part(k, &n),
            Hit::Text(id) => self.edit(&id),
            Hit::Option(i) => self.choose(i),
            Hit::Do(d) => {
                self.from = from;
                self.act(d);
            }
            Hit::Guide(on) => self.show_guide(on),
            Hit::Read(i) => {
                if let Some(a) = self.reads.get(i).cloned() {
                    self.follow(a);
                }
            }
            Hit::No | Hit::Away => self.menu = None,
            Hit::Clip(c) => {
                self.menu = None;
                self.clip_do(c);
            }
            Hit::Bar(w) => self.grab(w),
            Hit::Yes => {
                if let Some(Menu::Ask(_, _, d)) = self.menu.take() {
                    self.act(d);
                }
            }
        }
        self.dirty = true;
    }

    pub(super) fn show_guide(&mut self, on: bool) {
        self.guide = on;
        self.doc = None;
        self.focus = None;
        self.scroll.jump(0.0);
        self.reader.forget();
    }

    pub(super) fn choose(&mut self, i: usize) {
        if let Some(Menu::Pick(p, _)) = self.menu.take() {
            if let Some(v) = prefs::choices(p).get(i) {
                self.put(p.key, Some(v));
            }
        }
    }

    /// The button went down. What moves or selects starts now; a button waits
    /// to be let go on, so that it can still be left.
    pub(super) fn down(&mut self) {
        self.focus = None;
        self.dirty = true;
        let Some((r, _, h)) = self.hit().cloned() else {
            self.menu = None;
            return;
        };
        match h {
            Hit::Text(_) | Hit::Find => self.click_text(h, r),
            Hit::Solid | Hit::Grip | Hit::Edge(_) | Hit::Away | Hit::Bar(_) => self.press(h, r),
            h => self.pressed = Some((h, r)),
        }
    }

    pub(super) fn up(&mut self) {
        self.drag = None;
        self.dirty = true;
        let Some((h, _)) = self.pressed.take() else { return };
        let there = self.hit().filter(|x| x.2 == h).map(|x| x.0);
        if let Some(r) = there {
            self.press(h, r);
        }
    }

    /// The right button: the menu of a text, or the desktop's for the window.
    pub(super) fn context(&mut self) {
        self.dirty = true;
        self.pressed = None;
        if self.menu.is_some() {
            self.menu = None;
            return;
        }
        let Some((r, _, h)) = self.hit().cloned() else { return };
        let Some((x, y)) = self.mouse else { return };
        match h {
            Hit::Grip => self.want_window = Some(Wish::Menu(x as i32, y as i32)),
            Hit::Text(_) | Hit::Find => {
                let id = if let Hit::Text(id) = &h { id.clone() } else { FIND.to_string() };
                let was = self.typing.as_deref() == Some(id.as_str());
                self.press(h, r);
                // A selection that was clicked into stays.
                let at = self.place_in(r, x);
                if !was || !self.field.range().contains(&at) {
                    (self.field.at, self.field.from) = (at, at);
                }
                self.text_menu(paint::canvas::rect(x, y, 1.0, 1.0));
            }
            _ => {}
        }
    }

    pub(super) fn moved(&mut self, x: f32, y: f32) {
        self.mouse = Some((x, y));
        match self.drag {
            Some(Drag::Select) => self.select_to(x),
            Some(Drag::Bar(w, below)) => self.pull(w, y - below),
            None => {}
        }
        let hit = self.hit().map(|h| h.2.clone());
        // As in other programs, a button keeps the arrow.
        self.cursor = match (&self.drag, &hit) {
            (Some(Drag::Select), _) | (None, Some(Hit::Text(_) | Hit::Find)) => Cursor::Text,
            (None, Some(Hit::Edge(4 | 8))) => Cursor::Across,
            (None, Some(Hit::Edge(1 | 2))) => Cursor::UpDown,
            (None, Some(Hit::Edge(5 | 10))) => Cursor::Falling,
            (None, Some(Hit::Edge(_))) => Cursor::Rising,
            _ => Cursor::Arrow,
        };
        match (hit, &mut self.menu) {
            (Some(Hit::Option(i)), Some(Menu::Pick(_, s))) => *s = i,
            (Some(Hit::Clip(c)), Some(Menu::Edit(s))) => *s = CMDS.iter().position(|x| x.0 == c).unwrap_or(0),
            _ => {}
        }
        self.dirty = true;
    }
}
