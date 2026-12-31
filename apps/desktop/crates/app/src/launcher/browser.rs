//! The folder shown in the details panel, and going about in it.

use super::App;
use crate::launcher::view;
use engine::files::{self, Item};
use host::{Host, Key, Mods};
use std::collections::BTreeSet;

/// The folder shown in the details panel.
#[derive(Clone, Debug, Default)]
pub struct Browser {
    pub dir: String,
    /// The folder the row stands for; going up stops there.
    pub root: String,
    pub items: Vec<Item>,
    pub at: usize,
    pub picked: BTreeSet<usize>,
    pub focus: bool,
    pub scroll: f32,
}

impl App {
    pub fn browse(&mut self, dir: String) {
        let items = files::list(&dir, false);
        if let Some(b) = &mut self.browser {
            let from = b.dir.clone();
            b.at = items.iter().position(|i| i.path == from).unwrap_or(0);
            b.dir = dir;
            b.items = items;
            b.picked.clear();
            b.scroll = 0.0;
        }
        self.describe();
        self.dirty = true;
    }

    pub(super) fn click_inside(&mut self, i: usize, twice: bool, host: &mut dyn Host) {
        let (ctrl, shift) = (self.mods.ctrl, self.mods.shift);
        self.picks.clear();
        let Some(b) = &mut self.browser else { return };
        b.focus = true;
        if twice {
            b.at = i;
            b.picked.clear();
            return self.enter_inside(host);
        }
        if shift {
            let (a, z) = (b.at.min(i), b.at.max(i));
            b.picked.extend(a..=z);
        } else if ctrl {
            if b.picked.is_empty() {
                b.picked.insert(b.at);
            }
            if !b.picked.remove(&i) {
                b.picked.insert(i);
            }
        } else {
            b.picked.clear();
        }
        b.at = i;
        self.describe();
    }

    fn enter_inside(&mut self, host: &mut dyn Host) {
        let Some(b) = &self.browser else { return };
        match b.items.get(b.at) {
            Some(i) if i.dir && b.picked.is_empty() => self.browse(i.path.clone()),
            Some(_) => self.run(0, host),
            None => {}
        }
    }

    pub(super) fn up(&mut self) {
        let Some(b) = &mut self.browser else { return };
        if b.dir == b.root {
            b.focus = false;
            self.describe();
        } else {
            let p = engine::dirs::above(&b.dir);
            self.browse(p);
        }
    }

    pub(super) fn focus_browser(&mut self) {
        if let Some(b) = self.browser.as_mut().filter(|b| !b.items.is_empty()) {
            b.focus = true;
            self.picks.clear();
            self.describe();
        }
    }

    pub(super) fn leave_browser(&mut self) {
        if let Some(b) = &mut self.browser {
            b.focus = false;
            b.picked.clear();
        }
    }

    pub(super) fn browser_key(&mut self, key: Key, mods: Mods, host: &mut dyn Host) -> bool {
        let cols = view::INSIDE_COLUMNS;
        let Some(b) = &mut self.browser else { return false };
        let n = b.items.len();
        let to = match key {
            Key::Left => {
                if b.at % cols == 0 && !mods.shift {
                    b.focus = false;
                    b.picked.clear();
                    self.describe();
                    return true;
                }
                Some(b.at.saturating_sub(1))
            }
            Key::Right => Some(b.at + 1),
            Key::Up => b.at.checked_sub(cols),
            Key::Down => Some(b.at + cols),
            Key::Home => Some(0),
            Key::End => Some(n.max(1) - 1),
            Key::Char(' ') => {
                if !b.picked.remove(&b.at) {
                    b.picked.insert(b.at);
                }
                Some(b.at + 1)
            }
            Key::Enter if !mods.ctrl => {
                self.enter_inside(host);
                return true;
            }
            Key::Backspace => {
                self.up();
                return true;
            }
            Key::Tab | Key::Escape => {
                self.back();
                return true;
            }
            Key::Char('a') if mods.ctrl => {
                b.picked = (0..n).collect();
                self.describe();
                return true;
            }
            _ => return false,
        };
        if let Some(t) = to.filter(|_| n > 0) {
            let t = t.min(n - 1);
            if mods.shift {
                b.picked.extend(b.at.min(t)..=b.at.max(t));
            } else if !matches!(key, Key::Char(_)) && !mods.ctrl {
                b.picked.clear();
            }
            b.at = t;
            view::show_inside(b);
            self.describe();
        }
        true
    }
}
