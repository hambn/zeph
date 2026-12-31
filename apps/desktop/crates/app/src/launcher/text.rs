//! What is typed, and what it turns into: a tool, a filter, a word to
//! complete.

use super::{App, filters};
use super::menus::Over;
use super::viewer::Look;
use crate::{tools, prefs};
use crate::item::{About, Mode, What};
use engine::search;
use filters::Filter;

impl App {
    /// One step out: a menu, then what was picked, then the text, then the mode, then the window.
    pub(super) fn back(&mut self) {
        if !matches!(self.menu.over, Over::None) {
            self.menu.over = Over::None;
        } else if self.looks_closely() {
            self.viewer_does(Look::Close);
        } else if self.browser.as_ref().is_some_and(|b| b.focus) {
            if let Some(b) = &mut self.browser {
                b.focus = false;
                b.picked.clear();
            }
            self.describe();
        } else if !self.picks.items.is_empty() {
            self.unpick();
        } else if !self.field.text.is_empty() {
            self.field.set("");
            self.changed();
        } else if !self.filters.is_empty() {
            self.filters.clear();
            self.changed();
        } else if self.mode != Mode::Home {
            self.enter(Mode::Home);
        } else {
            self.want_hide = true;
        }
    }

    /// "d monarch" and "dictionary monarch" ask that tool directly.
    fn keyword(&self) -> Option<(Mode, String, String)> {
        let (word, rest) = self.field.text.split_once(' ')?;
        if word == self.literal || !prefs::on(&self.world.set, "home.keywords") {
            return None;
        }
        // A word of the user's own means what they made it mean.
        if self.kept(word).is_some() {
            return None;
        }
        // "video player" may be the name of a program.
        let start = search::fold(&self.field.text);
        if word.len() > 1 && self.world.apps.iter().any(|p| !p.hidden && search::fold(&p.name).starts_with(&(start.trim_end().to_string() + " "))) {
            return None;
        }
        self.word_for(word).map(|m| (m, word.to_string(), rest.trim_start().to_string()))
    }

    /// The tool a keyword stands for.
    pub fn word_for(&self, word: &str) -> Option<Mode> {
        let w = word.to_lowercase();
        self.world.modes.iter().find(|m| prefs::list(&self.world.set, &format!("{}.words", m.id())).iter().any(|k| *k == w)).map(|m| m.mode).map(|m| if m == Mode::Maths && matches!(w.as_str(), "g" | "graph" | "plot") { Mode::Graph } else { m })
    }

    /// Out of a mode, back to the word that led there if one did.
    pub(super) fn leave(&mut self) {
        let word = self.came.take();
        self.enter(Mode::Home);
        if let Some(w) = word {
            self.field.set(&w);
            self.literal = w;
            self.changed();
        }
    }

    pub fn is_home(&self) -> bool {
        self.mode == Mode::Home && self.field.text.trim().is_empty()
    }

    pub fn changed(&mut self) {
        tools::ALL.iter().for_each(|f| f.changed(self));
        // Nothing is to be done with files that are no longer seen.
        self.picks.clear();
        self.take_filters();
        // One character opens these directly.
        if self.mode == Mode::Home {
            if self.field.text.is_empty() {
                self.literal.clear();
            }
            if let Some((m, word, rest)) = self.keyword() {
                self.enter(m);
                self.came = Some(word);
                if !rest.is_empty() {
                    self.field.set(&rest);
                    self.changed();
                }
                return;
            }
            let typed = &self.field.text;
            let mut c = typed.chars();
            let first = c.next().filter(|_| c.next().is_none());
            if first == Some('?') {
                return self.enter(Mode::Help);
            }
            if let Some(m) = first.and_then(|c| tools::ALL.iter().find(|f| f.opens() == Some(c))).map(|f| f.about().mode).filter(|m| self.world.has(*m)) {
                return self.enter(m);
            }
        }
        // Keep the files found so far until better ones arrive, so the list
        // does not jump with every letter.
        self.rebuild(false);
        self.find_files();
        self.ask_extension();
    }

    /// The word at the end of the text, where filters are written.
    pub fn last_word(&self) -> Option<String> {
        self.field.text.rsplit(' ').next().filter(|w| self.field.at_end() && w.len() > 1).map(String::from)
    }

    pub(super) fn drop_word(&mut self) {
        let t = self.field.text.rsplit_once(' ').map_or("", |t| t.0).trim_end().to_string();
        self.field.set(&t);
    }

    /// ".pdf " becomes a chip as soon as it is written.
    fn take_filters(&mut self) {
        if !self.field.at_end() || !self.field.text.ends_with(' ') {
            return;
        }
        let t = self.field.text.trim_end();
        let (rest, w) = t.rsplit_once(' ').unwrap_or(("", t));
        // On the first page only a text that starts with one: "report .pdf"
        // there may as well be a name.
        let Some(f) = filters::sure(self.mode, w).filter(|_| self.mode != Mode::Home || (rest.is_empty() && self.world.has(Mode::Files))) else { return };
        let rest = rest.trim_end().to_string();
        if self.mode == Mode::Home {
            self.enter(Mode::Files);
        }
        self.field.set(&if rest.is_empty() { rest } else { rest + " " });
        filters::add(&mut self.filters, f);
    }

    pub fn filter(&mut self, f: Filter) {
        let files = !matches!(f, Filter::Site(_) | Filter::Of(_) | Filter::Since(..));
        if self.mode == Mode::Home || (files && self.mode != Mode::Files) {
            let t = self.field.text.clone();
            self.enter(Mode::Files);
            self.field.set(&t);
        }
        if self.filters.contains(&f) {
            self.filters.retain(|x| *x != f);
        } else {
            filters::add(&mut self.filters, f);
        }
        self.changed();
    }

    /// The tool whose name is being typed.
    pub fn named_mode(&self) -> Option<Mode> {
        if self.mode != Mode::Home {
            return None;
        }
        let q = self.field.text.trim().to_lowercase();
        let starts = |m: &&About| m.name.to_lowercase().starts_with(&q) || m.words.split(' ').any(|w| w == q);
        (q.len() >= 2).then(|| self.world.modes.iter().copied().find(starts)).flatten().map(|m| m.mode).or_else(|| self.word_for(&q))
    }

    /// The rest of the best match, shown after what is typed.
    pub fn ghost(&self) -> Option<String> {
        if self.mode != Mode::Home || !self.field.at_end() || self.field.text.len() < 2 {
            return None;
        }
        let r = self.list.rows.get(self.list.sel)?;
        if !matches!(r.what, What::App(_) | What::Panel(_) | What::File(_) | What::Mode(_)) {
            return None;
        }
        let (t, q) = (&r.title, &self.field.text);
        let rest = t.get(q.len()..)?;
        (t.get(..q.len())?.eq_ignore_ascii_case(q) && !rest.is_empty()).then(|| rest.to_string())
    }

    pub(super) fn accept(&mut self) {
        if let Some(g) = self.ghost() {
            let t = self.field.text.clone() + &g;
            self.field.set(&t);
            self.changed();
        }
    }

    /// As if it was typed.
    pub fn type_in(&mut self, text: &str) {
        self.field.set(text);
        self.changed();
    }
}
