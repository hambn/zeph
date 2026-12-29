//! What the list holds, and which of it is chosen.

use super::{App, details, home, rows};
use super::browser::Browser;
use super::menus::Over;
use crate::{features, load};
use crate::item::{Mode, What};
use crate::launcher::{hero, view};
use crate::work::{Done, Lane};
use engine::files;
use std::time::Instant;

impl App {
    pub fn enter(&mut self, mode: Mode) {
        if mode != Mode::Home {
            load::opened(mode);
        }
        // Graphs are a side of maths.
        self.mode = if mode == Mode::Graph { Mode::Maths } else { mode };
        self.came = None;
        self.tab = (mode == Mode::Graph) as usize;
        self.field.set("");
        self.over = Over::None;
        self.found.clear();
        self.found_for.clear();
        self.filters.clear();
        self.waits = None;
        self.features.library.naming = None;
        if let Some(f) = features::of(mode) {
            f.enter(self);
        }
        self.rebuild(false);
        self.scroll.jump(0.0);
        self.blink = Instant::now();
    }

    /// The help, at the page of a feature.
    pub fn learn(&mut self, m: Mode) {
        self.enter(Mode::Help);
        if let Some(i) = self.rows.iter().position(|r| matches!(r.what, What::Mode(x) if x == m)) {
            self.select(i);
        }
    }

    /// The text or the mode changed: list again. `stay` keeps the selection.
    pub fn rebuild(&mut self, stay: bool) {
        // On the first page the best stays selected as more comes in, until
        // another is chosen.
        let kept = if stay && (self.sel > 0 || self.mode != Mode::Home) { self.rows.get(self.sel).map(|r| r.id.clone()) } else { None };
        let text = self.field.text.trim().to_string();
        features::ALL.iter().for_each(|f| f.typed(self, &text));
        self.tabs = rows::tabs(self);
        self.tab = self.tab.min(self.tabs.len().max(1) - 1);
        if self.is_home() {
            ((self.rows, self.heads), self.parts) = home::build(self);
        } else {
            (self.rows, self.heads) = rows::build(self);
        }
        self.sel = kept.and_then(|k| self.rows.iter().position(|r| r.id == k)).unwrap_or(if self.is_home() { self.parts.first() } else { 0 });
        self.hero = hero::of(self);
        view::arrange(self);
        if !stay {
            self.scroll.to = 0.0;
            if !self.field.text.is_empty() {
                self.scroll.jump(0.0);
            }
        }
        self.height.to = view::height(self);
        if !self.animate {
            self.height.jump(self.height.to);
        }
        self.look();
        view::place_selection(self, !stay);
        self.dirty = true;
    }

    /// The selection changed: describe it.
    pub fn look(&mut self) {
        self.opener = None;
        self.openers.clear();
        self.hero = hero::of(self);
        let Some(r) = self.rows.get(self.sel).cloned() else {
            self.details = None;
            self.browser = None;
            return;
        };
        features::ALL.iter().for_each(|f| f.selected(self, &r.what));
        if let (What::File(i), false) = (&r.what, self.is_home()) {
            if self.facts.as_ref().is_none_or(|f| f.0 != i.path) {
                self.facts = Some((i.path.clone(), None));
                self.browser = None;
                self.go_in = false;
                let p = i.path.clone();
                self.kit.work.run(Lane::Look, move || {
                    let f = files::facts(&p);
                    Some(Box::new(move |a: &mut App| {
                        if a.facts.as_ref().is_some_and(|x| x.0 == p) {
                            if let Some(f) = f.as_ref().filter(|f| f.mime == "inode/directory") {
                                a.browser = Some(Browser { dir: p.clone(), root: p.clone(), items: f.inside.clone(), ..Browser::default() });
                            }
                            a.facts = Some((p, f));
                            a.describe();
                            if a.go_in {
                                a.focus_browser();
                            }
                            a.dirty = true;
                        }
                    }) as Done)
                });
            }
        } else {
            self.browser = None;
        }
        self.describe();
    }

    pub fn describe(&mut self) {
        let row = self.rows.get(self.sel).cloned();
        self.details = row.map(|r| details::of(self, &r));
    }

    pub fn select(&mut self, i: usize) {
        if i < self.rows.len() && i != self.sel {
            self.sel = i;
            self.look();
            view::place_selection(self, false);
            self.dirty = true;
        }
    }

    pub fn set_tab(&mut self, i: usize) {
        self.tab = i;
        self.changed();
        self.scroll.jump(0.0);
    }

    /// Fetch what a mode asks the internet for. Only ever called for a key
    /// or a click that asked for it.
    pub fn fetch(&mut self, mode: Mode, text: String) {
        if let Some(f) = features::of(mode) {
            f.fetch(self, text);
        }
    }

    /// What was asked for has come, or why it has not.
    pub fn arrived(&mut self, r: Result<(), String>) {
        self.waits = None;
        if let Err(e) = r {
            self.tell(e);
        }
        self.rebuild(true);
    }

    /// Enter a mode with something typed already.
    pub fn show_text(&mut self, mode: Mode, text: &str) {
        if self.mode != mode {
            self.enter(mode);
        }
        self.type_in(text);
    }
}
