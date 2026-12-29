//! Selecting, copying and pasting in the fields.

use super::{ControlApp, FIND, INSET, TYPE};
use super::parts::{Cmd, Drag, Hit, Menu};
use paint::canvas::Rect;
use std::time::{Duration, Instant};

impl ControlApp {
    pub(super) fn text_menu(&mut self, from: Rect) {
        self.from = from;
        self.menu = Some(Menu::Edit(usize::MAX));
    }

    /// Put text on the clipboard. It does not come back as news, so it is
    /// remembered here for pasting.
    pub(super) fn copy(&mut self, t: String) {
        self.clip = t.clone();
        self.want_copy = Some(t);
    }

    /// Whether this can be done to the text that is typed in.
    pub fn can(&self, c: Cmd) -> bool {
        match c {
            Cmd::Cut | Cmd::Copy => !self.field.selected().is_empty(),
            Cmd::Paste => !self.clip.is_empty(),
            Cmd::All => !self.field.text.is_empty(),
        }
    }

    pub(super) fn clip_do(&mut self, c: Cmd) {
        if self.typing.is_none() || !self.can(c) {
            return;
        }
        match c {
            Cmd::All => self.field.select_all(),
            Cmd::Cut | Cmd::Copy => {
                self.copy(self.field.selected().to_string());
                if c == Cmd::Cut {
                    self.field.insert("");
                }
            }
            Cmd::Paste => {
                let t = self.clip.trim().to_string();
                self.field.insert(&t);
            }
        }
        self.typed = Instant::now();
    }

    /// The place in the typed text under `x`, for the field that stands at `r`.
    pub(super) fn place_in(&mut self, r: Rect, x: f32) -> usize {
        let inset = if self.typing.as_deref() == Some(FIND) { INSET.0 } else { INSET.1 };
        let fonts = &mut self.kit.fonts;
        self.field.nearest(x - r.x - inset + self.slid, |t| fonts.width(t, TYPE, paint::text::Weight::Regular))
    }

    /// A click places the caret, twice takes a word, three times everything.
    pub(super) fn click_text(&mut self, h: Hit, r: Rect) {
        let id = if let Hit::Text(id) = &h { id.clone() } else { FIND.to_string() };
        let was = self.typing.as_deref() == Some(id.as_str());
        self.press(h, r);
        let Some((x, y)) = self.mouse else { return };
        let count = match self.clicked {
            Some((t, cx, cy, n)) if was && t.elapsed() < Duration::from_millis(400) && (x - cx).abs() < 5.0 && (y - cy).abs() < 5.0 => n + 1,
            _ => 1,
        };
        self.clicked = Some((Instant::now(), x, y, count));
        let at = self.place_in(r, x);
        self.field.at = at;
        match count {
            1 => {
                if !(was && self.held.shift) {
                    self.field.from = at;
                }
                self.drag = Some(Drag::Select);
            }
            2 => self.field.select_word(),
            _ => self.field.select_all(),
        }
    }

    pub(super) fn select_to(&mut self, x: f32) {
        let hit = match self.typing.as_deref() {
            Some(FIND) => Hit::Find,
            Some(id) => Hit::Text(id.to_string()),
            None => return,
        };
        if let Some(r) = self.hits.iter().find(|h| h.2 == hit).map(|h| h.0) {
            self.field.at = self.place_in(r, x);
            self.typed = Instant::now();
        }
    }
}
