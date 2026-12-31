//! Several files of the list chosen at once.

use super::App;
use crate::item::{Icon, Row, What};
use crate::launcher::rows;
use engine::files::Item;

/// They are kept by themselves and not by where they are, as the list may
/// change under them.
#[derive(Default)]
pub struct Picks {
    pub items: Vec<Item>,
    /// The rows between which they were last chosen in one go.
    from: String,
    to: String,
}

impl Picks {
    pub fn has(&self, path: &str) -> bool {
        self.items.iter().any(|i| i.path == path)
    }

    pub fn clear(&mut self) {
        *self = Picks::default();
    }

    /// The first few of them, for a picture of them all.
    pub fn icons(&self) -> Vec<Icon> {
        self.items.iter().take(3).map(|i| rows::file_row(i.clone()).icon).collect()
    }
}

fn file(r: &Row) -> Option<&Item> {
    if let What::File(i) = &r.what { Some(i) } else { None }
}

impl App {
    /// The file or folder a row stands for, where several can be chosen.
    fn pickable(&self, i: usize) -> Option<&Item> {
        self.list.rows.get(i).filter(|_| !self.is_home()).and_then(file)
    }

    pub(super) fn is_picked(&self, i: usize) -> bool {
        self.pickable(i).is_some_and(|f| self.picks.has(&f.path))
    }

    /// Whether what is said beside the list is about what was picked, and not
    /// about the selected row.
    pub fn about_picks(&self) -> bool {
        match &self.picks.items[..] {
            [] => false,
            [one] => self.pickable(self.list.sel).is_none_or(|i| i.path != one.path),
            _ => true,
        }
    }

    fn picked(&mut self) {
        // It is said beside the list, in place of a folder's contents.
        self.leave_browser();
        self.describe();
        self.dirty = true;
    }

    /// Pick one more, or leave it out again. Says whether it can be picked.
    pub(super) fn pick(&mut self, i: usize) -> bool {
        let Some(it) = self.pickable(i).cloned() else { return false };
        if self.picks.has(&it.path) {
            self.picks.items.retain(|p| p.path != it.path);
        } else {
            self.picks.items.push(it);
        }
        let id = self.list.rows[i].id.clone();
        (self.picks.from, self.picks.to) = (id.clone(), id);
        self.picked();
        true
    }

    /// Pick everything from where picking began up to this row.
    pub(super) fn pick_to(&mut self, i: usize) -> bool {
        if self.pickable(i).is_none() && self.picks.items.is_empty() {
            return false;
        }
        let place = |id: &str| self.list.rows.iter().position(|r| r.id == id && !id.is_empty());
        let from = place(&self.picks.from).unwrap_or(i);
        let was = place(&self.picks.to).unwrap_or(from);
        let span = |to: usize| self.list.rows[from.min(to)..=from.max(to)].iter().filter_map(file).cloned().collect::<Vec<_>>();
        // What was in the span before but no longer is goes.
        let (old, new) = (span(was), span(i));
        self.picks.items.retain(|p| !old.iter().any(|o| o.path == p.path));
        for it in new {
            if !self.picks.has(&it.path) {
                self.picks.items.push(it);
            }
        }
        (self.picks.from, self.picks.to) = (self.list.rows[from].id.clone(), self.list.rows[i].id.clone());
        self.picked();
        true
    }

    /// Shift with an arrow: pick on from the selected row, by one row.
    pub(super) fn pick_along(&mut self, down: bool) -> bool {
        let sel = self.list.sel;
        let on = self.list.rows.get(sel).map(|r| r.id.clone()).unwrap_or_default();
        if self.pickable(sel).is_none() && (self.picks.items.is_empty() || self.picks.to != on) {
            return false;
        }
        if self.picks.to != on {
            self.picks.from = on.clone();
            self.picks.to = on;
        }
        // The first press takes the row it starts on and the next.
        let next = self.beside(sel, 0, if down { 1 } else { -1 }).unwrap_or(sel);
        self.pick_to(next);
        self.select(next);
        true
    }

    /// Pick every file in the list. Says whether there is one.
    pub(super) fn pick_all(&mut self) -> bool {
        if self.is_home() || !self.list.rows.iter().any(|r| file(r).is_some()) {
            return false;
        }
        self.picks.clear();
        let mut all: Vec<Item> = Vec::new();
        for i in self.list.rows.iter().filter_map(file) {
            if !all.iter().any(|a| a.path == i.path) {
                all.push(i.clone());
            }
        }
        self.picks.items = all;
        self.picked();
        true
    }

    /// Back to the selected row alone.
    pub(super) fn unpick(&mut self) {
        if !self.picks.items.is_empty() {
            self.picks.clear();
            self.describe();
            self.dirty = true;
        }
    }
}
