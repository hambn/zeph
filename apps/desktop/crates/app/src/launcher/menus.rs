//! Menus and questions, and what is chosen in them.

use super::{App, Hit};
use crate::item::{Act, Action, Mode, What};
use crate::launcher::{act, view};
use crate::ui::field::{Edit, Field};
use engine::search;
use crate::ui::spring::Spring;
use host::{Host, Key, Mods};
use paint::canvas::Rect;

/// What floats above the rest.
#[derive(Clone, Debug)]
pub enum Over {
    None,
    Tools(usize),
    /// One of `Menu::choices`, and what is typed to find it.
    Actions(usize, Field),
    Confirm { ask: String, yes: &'static str, act: Act },
}

/// The open menu or question.
pub struct Menu {
    pub over: Over,
    /// What to draw while it closes.
    pub shade: Over,
    /// What was pressed, which grows into the menu.
    pub from: Rect,
    pub grow: Spring,
    /// What it offers, and whether these are the actions of the selected row.
    pub choices: Vec<Action>,
    pub own: bool,
}

impl Default for Menu {
    fn default() -> Menu {
        Menu { over: Over::None, shade: Over::None, from: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }, grow: Spring::new(0.0, 24.0), choices: Vec::new(), own: false }
    }
}

impl App {
    pub fn menu_of_actions(&mut self) {
        if matches!(self.mode,Mode::Ocr|Mode::Stt) {
            let mut items=Vec::new();
            for act in &self.pointer.doings {
                if let Act::Menu(m)=act {items.extend(m.iter().cloned());}
            }
            if !items.is_empty(){return self.popup(items);}
        }
        if let Some(d) = self.details.as_ref().filter(|d| !d.acts.is_empty()) {
            self.menu.choices = d.acts.clone();
            self.menu.own = true;
            self.show_over(Over::Actions(0, Field::default()));
        }
    }

    /// Offer a few things to do, where the pointer or the selection is.
    pub fn popup(&mut self, acts: Vec<Action>) {
        self.menu.choices = acts;
        self.menu.own = false;
        self.show_over(Over::Actions(0, Field::default()));
    }

    /// Let something open out of what was pressed.
    pub fn show_over(&mut self, o: Over) {
        let find = |h: &Hit| self.pointer.hits.iter().rev().find(|x| x.1 == *h).map(|x| x.0);
        let pressed = if self.pointer.moved { self.pointer.at.and_then(|m| self.pointer.hits.iter().rev().find(|h| h.0.contains(m.0, m.1))).filter(|h| h.1 != Hit::Solid).map(|h| h.0) } else { None };
        let from = pressed.or_else(|| match &o {
            Over::Tools(_) => find(&Hit::Tools),
            Over::Actions(..) if self.menu.own => find(&Hit::More).or_else(|| find(&Hit::Row(self.list.sel))),
            _ => find(&Hit::Act(0)).or_else(|| find(&Hit::Row(self.list.sel))),
        });
        self.menu.from = from.unwrap_or(view::middle());
        self.menu.grow.jump(0.0);
        self.menu.over = o;
        self.dirty = true;
    }

    pub(super) fn over_menu(&self) -> bool {
        let r = view::over_rect(self, &self.menu.over);
        self.pointer.at.is_some_and(|m| r.contains(m.0, m.1))
    }

    /// The settings, at the page of what is selected or open.
    pub(super) fn settings(&mut self, host: &mut dyn Host) {
        let mode = match self.list.rows.get(self.list.sel).map(|r| &r.what) {
            Some(What::Mode(m)) => *m,
            _ => self.mode,
        };
        self.menu.over = Over::None;
        act::run(self, Act::Settings(mode.about().map(|m| m.id()).unwrap_or_default()), host);
    }

    /// The first of the tools is all of them, and after the last come the settings.
    pub(super) fn enter_tool(&mut self, i: usize, host: &mut dyn Host) {
        if i > self.world.modes.len() {
            return self.settings(host);
        }
        self.enter(if i == 0 { Mode::Home } else { self.world.modes.get(i - 1).map_or(Mode::Home, |m| m.mode) });
    }

    /// The actions the open menu shows, by their place in the full list.
    pub fn options(&self) -> Vec<usize> {
        let Over::Actions(_, f) = (if matches!(self.menu.over, Over::None) { &self.menu.shade } else { &self.menu.over }) else { return Vec::new() };
        let q = search::fold(&f.text);
        (0..self.menu.choices.len()).filter(|i| q.is_empty() || search::score(&q, &search::fold(&self.menu.choices[*i].name)) > 30.0).collect()
    }

    pub(super) fn choose(&mut self, i: usize, host: &mut dyn Host) {
        if let Some(a) = self.options().get(i).copied() {
            self.menu.over = Over::None;
            if self.menu.own {
                self.run(a, host);
            } else {
                act::run(self, self.menu.choices[a].act.clone(), host);
            }
        }
    }

    pub(super) fn confirm(&mut self, host: &mut dyn Host) {
        if let Over::Confirm { act, .. } = std::mem::replace(&mut self.menu.over, Over::None) {
            act::run(self, act, host);
        }
    }

    pub(super) fn menu_key(&mut self, key: Key, mods: Mods, host: &mut dyn Host) {
        let options = self.options().len();
        match (&mut self.menu.over, key) {
            (_, Key::Escape | Key::F(10) | Key::Menu) => self.menu.over = Over::None,
            (Over::Tools(_), Key::Tab) => self.menu.over = Over::None,
            (Over::Confirm { .. }, Key::Enter) => self.confirm(host),
            (Over::Confirm { .. }, _) => {}
            (Over::Tools(s), k) => {
                let n = self.world.modes.len() + 2;
                let rows = n.div_ceil(2);
                let now = if *s >= n { 0 } else { *s };
                match k {
                    Key::Enter => return self.enter_tool(now, host),
                    _ if *s >= n => *s = 0,
                    Key::Down => *s = (now + 1) % n,
                    Key::Up => *s = (now + n - 1) % n,
                    Key::Left | Key::Right => *s = if now >= rows { now - rows } else { (now + rows).min(n - 1) },
                    _ => {}
                }
                if let (Key::Char(c), true) = (k, mods.ctrl)
                    && let Some(m) = self.world.modes.iter().find(|m| m.key == c).map(|m| m.mode) {
                        self.enter(m);
                    }
            }
            (Over::Actions(s, f), k) => match k {
                Key::Enter => {
                    let s = *s;
                    self.choose(s, host);
                }
                Key::Down if options > 0 => *s = (*s + 1) % options,
                Key::Up if options > 0 => *s = (*s + options - 1) % options,
                Key::Char('k') if mods.ctrl => self.menu.over = Over::None,
                k => {
                    if let Edit::Changed = f.key(k, mods) {
                        *s = 0;
                    }
                }
            },
            (Over::None, _) => {}
        }
    }
}
