//! What the keys do.

use super::{App, filters};
use super::menus::Over;
use crate::item::{Art, Mode, What};
use crate::launcher::view;
use crate::tools;
use crate::ui::field::Edit;
use host::{Clip, Host, Key, Mods};

impl App {
    pub(super) fn key(&mut self, key: Key, letter: char, mods: Mods, host: &mut dyn Host) {
        if !matches!(self.menu.over, Over::None) {
            return self.menu_key(key, mods, host);
        }
        if self.looks_closely() && self.viewer_key(key, letter, mods) {
            return;
        }
        if self.browser.as_ref().is_some_and(|b| b.focus) && self.browser_key(key, mods, host) {
            return;
        }
        if mods.ctrl && !mods.alt {
            if let Some(m) = self.world.modes.iter().find(|m| m.key == letter && !mods.shift).map(|m| m.mode) {
                return self.enter(if self.mode == m { Mode::Home } else { m });
            }
            if tools::ALL.iter().any(|f| f.chord(self, letter, mods)) {
                return;
            }
            match letter {
                'k' => return self.menu_of_actions(),
                // Once more, or without a text, it is the files that are meant.
                'a' if self.field.selected() == self.field.text && self.pick_all() => return self.field.from = self.field.at,
                'a' => return self.field.select_all(),
                ' ' if self.pick(self.list.sel) => return,
                'c' if self.picks.items.is_empty() && !self.field.selected().is_empty() => return host.copy(&Clip::Text(self.field.selected().to_string())),
                'x' if !self.field.selected().is_empty() => {
                    host.copy(&Clip::Text(self.field.selected().to_string()));
                    self.field.insert("");
                    return self.changed();
                }
                'v' => {
                    if let Some(Clip::Text(t)) = &self.world.clip {
                        self.field.insert(t.trim());
                        self.changed();
                    }
                    return;
                }
                '/' => return self.learn(self.mode),
                ',' => return self.settings(host),
                _ => {}
            }
        }
        if mods.alt
            && let Some(d) = letter.to_digit(10).filter(|d| *d > 0) {
                if (d as usize) <= self.list.rows.len() {
                    self.unpick();
                    self.select(d as usize - 1);
                    self.run(0, host);
                }
                return;
            }
        // Keys the selected thing's own actions ask for.
        if let Some(i) = self.details.as_ref().and_then(|d| d.acts.iter().position(|a| pressed(a.key, key, letter, mods))) {
            let editing = matches!(key, Key::Delete | Key::Backspace) && !self.field.at_end();
            if !editing {
                return self.run(i, host);
            }
        }
        if tools::of(self.mode).is_some_and(|f| f.key(self, key, letter, mods, host)) {
            return;
        }
        let grid = view::grid(self);
        let n = self.list.rows.len();
        match key {
            Key::Escape => self.back(),
            Key::Enter => self.run(mods.ctrl as usize, host),
            Key::F(1) => self.learn(self.mode),
            Key::F(10) => self.show_over(Over::Tools(0)),
            Key::Menu => self.menu_of_actions(),
            Key::Backspace if self.field.text.is_empty() && !self.filters.is_empty() => {
                self.filters.pop();
                self.changed();
            }
            Key::Backspace if self.field.text.is_empty() && self.mode != Mode::Home => self.leave(),
            Key::Tab => self.tab_key(mods.shift),
            Key::Up | Key::Down if mods.shift && self.pick_along(key == Key::Down) => {}
            Key::Up if n > 0 => match self.beside(self.list.sel, 0, -1) {
                Some(i) => self.select(i),
                None if !grid => self.select(n - 1),
                None => {}
            },
            Key::Down if n > 0 => match self.beside(self.list.sel, 0, 1) {
                Some(i) => self.select(i),
                None if !grid => self.select(0),
                None => {}
            },
            Key::PageUp | Key::PageDown if self.details.as_ref().is_some_and(|d| matches!(d.art, Art::Doc(_))) => {
                let by = self.reader.page();
                self.reader.by(if key == Key::PageDown { by } else { -by }, false);
                self.dirty = true;
            }
            Key::PageUp | Key::PageDown => {
                let i = (0..8).fold(self.list.sel, |i, _| self.beside(i, 0, if key == Key::PageDown { 1 } else { -1 }).unwrap_or(i));
                self.select(i);
            }
            Key::Left if grid && !mods.shift => match self.beside(self.list.sel, -1, 0) {
                Some(i) => self.select(i),
                None if !self.is_home() => self.select(self.list.sel.saturating_sub(1)),
                None => {}
            },
            Key::Right if grid && !mods.shift => match self.beside(self.list.sel, 1, 0) {
                Some(i) => self.select(i),
                None if !self.is_home() => self.select((self.list.sel + 1).min(n.max(1) - 1)),
                None => {}
            },
            Key::Right if self.opener.is_some() || (self.field.at_end() && self.openers.len() > 1) => {
                self.opener = Some(self.opener.map_or(1, |o| (o + 1).min(self.openers.len() - 1)));
                self.describe();
            }
            Key::Left if self.opener.is_some() => {
                self.opener = self.opener.filter(|o| *o > 1).map(|o| o - 1);
                self.describe();
            }
            Key::Right if self.field.at_end() && self.ghost().is_some() => self.accept(),
            Key::Right if self.field.at_end() && self.browser.is_some() => self.focus_browser(),
            _ => match self.field.key(key, mods) {
                Edit::Changed => self.changed(),
                Edit::Moved | Edit::No => {}
            },
        }
    }

    /// The nearest row in one direction, by where they are.
    pub(super) fn beside(&self, from: usize, dx: i32, dy: i32) -> Option<usize> {
        let at = self.list.spots.get(from)?.r;
        let (cx, cy) = at.center();
        let gap = |a0: f32, a1: f32, b0: f32, b1: f32| (b0 - a1).max(a0 - b1).max(0.0);
        let far = self.list.spots.iter().enumerate().filter_map(|(i, s)| {
            let (x, y) = s.r.center();
            let (gx, gy) = (gap(at.x, at.right(), s.r.x, s.r.right()), gap(at.y, at.bottom(), s.r.y, s.r.bottom()));
            // First what lies straight ahead, then what is a little aside.
            let (ahead, on, aside, off) = if dy != 0 { ((y - cy) * dy as f32, gy, gx, (x - cx).abs()) } else { ((x - cx) * dx as f32, gx, gy, (y - cy).abs()) };
            let clear = if dy != 0 { aside == 0.0 || on > 0.0 || ahead > at.h } else { aside < at.h };
            (ahead > 1.0 && clear && (dy == 0 || (s.r.y - at.y).abs() > 1.0)).then_some((on + aside * 4.0 + off * 0.02, i))
        });
        far.min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1)
    }

    fn tab_key(&mut self, back: bool) {
        if let Some(m) = self.named_mode() {
            return self.enter(m);
        }
        if self.ghost().is_some() {
            return self.accept();
        }
        if let Some(w) = self.last_word().filter(|_| !back) {
            if let Some(f) = filters::maybe(self, &w) {
                self.drop_word();
                return self.filter(f);
            }
            if let Some(i) = filters::tab(self, &w) {
                self.drop_word();
                return self.set_tab(i);
            }
        }
        let on = self.list.rows.get(self.list.sel).map(|r| r.what.clone());
        if !back && on.as_ref().is_some_and(|w| tools::ALL.iter().any(|f| f.tab(self, w))) {
            return;
        }
        // A folder is gone into; Ctrl changes the tab even then.
        let folder = matches!(on, Some(What::File(i)) if i.dir);
        let tabs = if folder && !self.mods.ctrl && !back { 0 } else { self.tabs.len() };
        if tabs > 0 {
            return self.set_tab((self.tab + if back { tabs - 1 } else { 1 }) % tabs);
        }
        if self.browser.is_some() {
            return self.focus_browser();
        }
        if folder {
            self.go_in = true;
            return;
        }
        let n = self.list.rows.len();
        if n > 0 {
            self.select((self.list.sel + if back { n - 1 } else { 1 }) % n);
        }
    }
}

/// Whether the keys pressed are the ones written, such as "Ctrl+Shift+C".
pub(super) fn pressed(written: &str, key: Key, letter: char, m: Mods) -> bool {
    if written.is_empty() {
        return false;
    }
    let (mut ctrl, mut shift, mut alt, mut last) = (false, false, false, "");
    for p in written.split('+') {
        match p {
            "Ctrl" => ctrl = true,
            "Shift" => shift = true,
            "Alt" => alt = true,
            p => last = p,
        }
    }
    if (ctrl, shift, alt) != (m.ctrl, m.shift, m.alt) {
        return false;
    }
    match last {
        "Enter" => key == Key::Enter,
        "Delete" => key == Key::Delete,
        "Space" => key == Key::Char(' '),
        "Left" => key == Key::Left,
        "Right" => key == Key::Right,
        "Up" => key == Key::Up,
        "Down" => key == Key::Down,
        l => l.len() == 1 && l.to_ascii_lowercase().starts_with(letter),
    }
}
