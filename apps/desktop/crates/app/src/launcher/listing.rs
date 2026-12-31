//! What the list holds, and which of it is chosen.

use super::{App, details, home, rows};
use super::browser::Browser;
use super::menus::Over;
use crate::{tools, load};
use crate::item::{Mode, Row, What};
use crate::launcher::{hero, view};
use crate::launcher::view::Spot;
use crate::ui::spring::Spring;
use crate::work::{Done, Lane};
use engine::files;
use std::time::Instant;

/// The list, and how it stands on the screen.
pub struct Listing {
    pub rows: Vec<Row>,
    /// Headings, by the row they come before.
    pub heads: Vec<(usize, String)>,
    /// Where each row is, from the top left of the list, and how tall they
    /// are together.
    pub spots: Vec<Spot>,
    pub total: f32,
    /// What the rows of the first page are.
    pub parts: home::Parts,
    pub sel: usize,
    pub scroll: Spring,
    /// Until when the scrollbar shows.
    pub bar_until: Option<Instant>,
    /// Where the mark of the selected row is.
    pub sel_x: Spring,
    pub sel_y: Spring,
    pub sel_w: Spring,
    pub sel_h: Spring,
}

impl Default for Listing {
    fn default() -> Listing {
        let mark = || Spring::new(0.0, 42.0);
        Listing {
            rows: Vec::new(),
            heads: Vec::new(),
            spots: Vec::new(),
            total: 0.0,
            parts: home::Parts::default(),
            sel: 0,
            scroll: Spring::new(0.0, 26.0),
            bar_until: None,
            sel_x: mark(),
            sel_y: mark(),
            sel_w: mark(),
            sel_h: mark(),
        }
    }
}

impl App {
    pub fn enter(&mut self, mode: Mode) {
        let prev = self.mode;
        if prev==Mode::Stt && mode!=Mode::Stt { tools::stt::acts::stop_silent(self); }
        if prev==Mode::Clipboard && mode!=Mode::Clipboard {crate::run::worker::stop_ocr();}
        if prev==Mode::Ocr && mode!=Mode::Ocr { crate::run::worker::stop_ocr(); self.tools.ocr.clear(); }
        if mode != Mode::Home {
            load::opened(mode);
        }
        // Graphs are a side of maths.
        self.back = None;
        self.picks.clear();
        self.mode = if mode == Mode::Graph { Mode::Maths } else { mode };
        if prev == Mode::Files && self.mode != Mode::Files && crate::prefs::get(&self.world.set, "files.ocr_when") == "Only in Files" {
            crate::run::worker::stop_index();
        }
        self.came = None;
        self.tab = (mode == Mode::Graph) as usize;
        self.field.set("");
        self.menu.over = Over::None;
        self.tools.files.clear();
        self.filters.clear();
        self.waits = None;
        self.tools.library.naming = None;
        if let Some(f) = tools::of(mode) {
            f.enter(self);
        }
        self.rebuild(false);
        self.list.scroll.jump(0.0);
        self.blink = Instant::now();
    }

    /// The help, at the page of a tool.
    pub fn learn(&mut self, m: Mode) {
        self.enter(Mode::Help);
        if let Some(i) = self.list.rows.iter().position(|r| matches!(r.what, What::Mode(x) if x == m)) {
            self.select(i);
        }
    }

    /// The text or the mode changed: list again. `stay` keeps the selection.
    pub fn rebuild(&mut self, stay: bool) {
        // While something is looked for, the best stays selected as more
        // comes in, until another is chosen.
        let inside = !self.picks.items.is_empty() || self.browser.as_ref().is_some_and(|b| b.focus);
        let best = self.mode == Mode::Home || (!self.field.text.is_empty() && !inside);
        let kept = if stay && (self.list.sel > 0 || !best) { self.list.rows.get(self.list.sel).map(|r| r.id.clone()) } else { None };
        let text = self.field.text.trim().to_string();
        tools::ALL.iter().for_each(|f| f.typed(self, &text));
        self.tabs = rows::tabs(self);
        self.tab = self.tab.min(self.tabs.len().max(1) - 1);
        if self.is_home() {
            ((self.list.rows, self.list.heads), self.list.parts) = home::build(self);
        } else {
            (self.list.rows, self.list.heads) = rows::build(self);
        }
        let place = |k: &str| self.list.rows.iter().position(|r| r.id == k);
        let back = self.back.as_ref().filter(|b| !b.id.is_empty()).and_then(|b| place(&b.id));
        self.list.sel = back.or_else(|| kept.and_then(|k| place(&k))).unwrap_or(if self.is_home() { self.list.parts.first() } else { 0 });
        self.hero = hero::of(self);
        view::arrange(self);
        if !stay {
            self.list.scroll.to = 0.0;
            if !self.field.text.is_empty() {
                self.list.scroll.jump(0.0);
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
        let Some(r) = self.list.rows.get(self.list.sel).cloned() else {
            self.details = None;
            self.browser = None;
            self.viewer = None;
            return;
        };
        tools::ALL.iter().for_each(|f| f.selected(self, &r.what));
        if let (What::File(i), false) = (&r.what, self.is_home()) {
            let at = self.place_in(&r);
            if self.facts.as_ref().is_none_or(|f| f.0 != i.path) || self.facts_at != at {
                self.facts = Some((i.path.clone(), None));
                self.facts_at = at;
                self.browser = None;
                self.go_in = false;
                let p = i.path.clone();
                self.kit.work.run(Lane::Look, move || {
                    let f = files::facts(&p, at);
                    Some(Box::new(move |a: &mut App| {
                        if a.facts_at == at && a.facts.as_ref().is_some_and(|x| x.0 == p) {
                            if let Some(f) = f.as_ref().filter(|f| f.mime == "inode/directory") {
                                a.browser = Some(Browser { dir: p.clone(), root: p.clone(), items: f.inside.clone(), ..Browser::default() });
                            }
                            a.facts = Some((p, f));
                            a.describe();
                            if a.go_in {
                                a.focus_browser();
                            }
                            a.back_inside();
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
        let row = self.list.rows.get(self.list.sel).cloned();
        self.details = row.map(|r| details::of(self, &r));
        self.keep_viewer();
    }

    pub fn select(&mut self, i: usize) {
        self.back = None;
        if i < self.list.rows.len() && i != self.list.sel {
            self.list.sel = i;
            self.look();
            view::place_selection(self, false);
            self.dirty = true;
        }
    }

    pub fn set_tab(&mut self, i: usize) {
        self.tab = i;
        self.changed();
        self.list.scroll.jump(0.0);
    }

    /// Fetch what a mode asks the internet for. Only ever called for a key
    /// or a click that asked for it.
    pub fn fetch(&mut self, mode: Mode, text: String) {
        if let Some(f) = tools::of(mode) {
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
