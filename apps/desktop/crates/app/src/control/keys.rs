//! What the keys do.

use super::{ControlApp, FIND, MENU_ROWS};
use super::parts::{CMDS, Cmd, Do, Hit, Menu, Scrolls};
use crate::control::view;
use crate::prefs;
use crate::ui::field::Edit;
use engine::folders;
use host::{Key, Mods};
use std::time::Instant;

impl ControlApp {
    pub(super) fn key(&mut self, key: Key, letter: char, mods: Mods) {
        self.dirty = true;
        self.typed = Instant::now();
        // A menu takes every key while it is open.
        if let Some(m) = &mut self.menu {
            match (key, m) {
                (Key::Escape, _) => self.menu = None,
                (Key::Down | Key::Up, Menu::Pick(p, s)) => {
                    let n = prefs::choices(p).len().max(1);
                    *s = (*s + if key == Key::Down { 1 } else { n - 1 }) % n;
                    self.first = self.first.clamp((*s + 1).saturating_sub(MENU_ROWS), *s);
                }
                // A letter leads to the first name that begins with it.
                (Key::Char(c), Menu::Pick(p, s)) => {
                    let all = prefs::choices(p);
                    let fits = |i: &usize| all[*i].to_lowercase().starts_with(c.to_ascii_lowercase());
                    if let Some(i) = (*s + 1..all.len()).chain(0..*s + 1).find(fits) {
                        *s = i;
                        self.first = self.first.clamp((i + 1).saturating_sub(MENU_ROWS), i);
                    }
                }
                (Key::Enter, Menu::Pick(_, s)) => {
                    let s = *s;
                    self.choose(s);
                }
                (Key::Tab | Key::Left | Key::Right | Key::Up | Key::Down, Menu::Ask(..)) => self.answer = !self.answer,
                (Key::Enter | Key::Char(' '), Menu::Ask(..)) => self.press(if self.answer { Hit::Yes } else { Hit::No }, self.from),
                (Key::Down | Key::Up, Menu::Edit(s)) => {
                    let (was, down) = (*s, key == Key::Down);
                    let n = CMDS.len();
                    let from = if was < n { was } else if down { n - 1 } else { 0 };
                    let next = (1..=n).map(|i| (from + if down { i } else { n - i }) % n).find(|i| self.can(CMDS[*i].0));
                    if let (Some(next), Some(Menu::Edit(s))) = (next, &mut self.menu) {
                        *s = next;
                    }
                }
                (Key::Enter | Key::Char(' '), Menu::Edit(s)) => {
                    if let Some(c) = CMDS.get(*s).map(|x| x.0) {
                        self.press(Hit::Clip(c), self.from);
                    }
                }
                _ => {}
            }
            return;
        }
        if mods.alt && matches!(key, Key::Left | Key::Right) {
            self.travel(key == Key::Right);
            return;
        }
        if key == Key::F(1) && self.tool().is_some() {
            self.settle();
            self.show_guide(true);
            return;
        }
        if mods.ctrl && matches!(letter, 'w' | 'q') {
            self.settle();
            self.want_close = true;
            return;
        }
        if mods.ctrl && letter == 'f' {
            self.edit(FIND);
            self.field.select_all();
            return;
        }
        let finding = self.typing.as_deref() == Some(FIND) && !self.sought().is_empty();
        if finding && matches!(key, Key::Up | Key::Down | Key::Enter) {
            // The field keeps the keyboard while the arrows go through.
            if key != Key::Enter || self.chosen.is_none() {
                self.walk(key != Key::Up);
            }
            if key == Key::Enter {
                self.settle();
            } else {
                self.edit(FIND);
            }
            return;
        }
        if self.typing.is_some() {
            match key {
                Key::Char(_) if mods.ctrl => match letter {
                    'a' => self.clip_do(Cmd::All),
                    'c' => self.clip_do(Cmd::Copy),
                    'x' => self.clip_do(Cmd::Cut),
                    'v' => self.clip_do(Cmd::Paste),
                    'z' | 'y' => {
                        self.field.undo(letter == 'y' || mods.shift);
                    }
                    _ => {}
                },
                // The menu key, or Shift+F10.
                Key::Menu => self.menu_at_field(),
                Key::F(10) if mods.shift => self.menu_at_field(),
                Key::Escape if self.typing.as_deref() == Some(FIND) => self.end_search(),
                // A setting goes back to what it was; what was typed into a form stays.
                Key::Escape if self.typing.as_deref().is_some_and(|id| prefs::pref(id).is_none()) => self.settle(),
                Key::Escape => self.typing = None,
                Key::Enter => {
                    let id = self.typing.clone().unwrap_or_default();
                    self.settle();
                    match id.as_str() {
                        "add.address" => self.act(Do::Fetch),
                        "add.name" => self.act(Do::Create),
                        "add.word" | "add.text" => self.act(Do::Shelve),
                        "models.browse" => self.act(Do::BrowseSearch),
                        _ if self.drafts.contains_key(&id) => {
                            if let Some(k) = [folders::SETTINGS].iter().chain(folders::ALL).find(|k| **k == id) {
                                self.act(Do::Place(k, false));
                            }
                        }
                        _ => {}
                    }
                }
                Key::Tab => {
                    self.focus = self.typing.clone().map(|t| if t == FIND { Hit::Find } else { Hit::Text(t) });
                    self.settle();
                    self.move_focus(mods.shift);
                }
                _ => {
                    if matches!(self.field.key(key, mods), Edit::Changed) && self.typing.as_deref() == Some(FIND) {
                        self.searched();
                    }
                }
            }
            return;
        }
        match key {
            Key::Escape if self.at == super::Nav::Browse && self.browse_detail.is_some() => self.browse_back(),
            Key::Escape if self.focus.is_some() => self.focus = None,
            // Never the window: that has its button, Ctrl+W, Ctrl+Q and Alt+F4.
            Key::Escape if !self.sought().is_empty() => self.end_search(),
            Key::Up | Key::Down if !self.sought().is_empty() => self.walk(key == Key::Down),
            Key::Backspace if !self.sought().is_empty() => {
                self.edit(FIND);
                self.field.key(key, mods);
                self.searched();
            }
            Key::Tab => self.move_focus(mods.shift),
            Key::Enter | Key::Char(' ') if self.focus.is_some() => {
                let f = self.focus.clone().unwrap();
                if let Some((r, _, h)) = self.hits.iter().find(|h| h.2 == f).cloned() {
                    self.press(h, r);
                }
            }
            Key::Up | Key::Down => {
                let i = self.nav.iter().position(|n| *n == self.at).unwrap_or(0);
                let n = self.nav.len();
                self.go(self.nav[(i + if key == Key::Down { 1 } else { n - 1 }) % n]);
                view::show_nav(self);
            }
            Key::Left | Key::Right if self.tool().is_some() => self.show_guide(key == Key::Right),
            Key::PageDown | Key::PageUp if self.guide && self.tool().is_some() => {
                let d = self.reader.page();
                self.reader.by(if key == Key::PageDown { d } else { -d }, false);
            }
            Key::PageDown | Key::PageUp => {
                let view = view::page_view(self).h;
                let d = if key == Key::PageDown { view * 0.8 } else { -view * 0.8 };
                self.scroll.to = (self.scroll.to + d).clamp(0.0, (self.total - view).max(0.0));
            }
            Key::Home | Key::End => {
                let w = if self.guide && self.tool().is_some() { Scrolls::Read } else { Scrolls::Page };
                self.scroll_to(w, if key == Key::End { f32::MAX } else { 0.0 }, true);
            }
            Key::Char(c) if !mods.ctrl && !mods.alt && !mods.logo && !c.is_whitespace() => {
                self.edit(FIND);
                self.field.insert(c.encode_utf8(&mut [0; 4]));
                self.searched();
            }
            _ => {}
        }
    }

    /// Something else is searched for: its results are listed from the top.
    fn searched(&mut self) {
        self.chosen = None;
        self.side.jump(0.0);
        if self.sought().is_empty() {
            self.field_emptied();
        }
    }

    /// The menu of the text field, under it, for the keyboard.
    fn menu_at_field(&mut self) {
        let hit = match self.typing.as_deref() {
            Some(FIND) => Hit::Find,
            Some(id) => Hit::Text(id.to_string()),
            None => return,
        };
        if let Some(r) = self.hits.iter().find(|h| h.2 == hit).map(|h| h.0) {
            self.text_menu(paint::canvas::rect(r.x + 10.0, r.bottom(), 1.0, 1.0));
        }
    }

    /// On to the next thing that can be pressed.
    fn move_focus(&mut self, back: bool) {
        let mut able: Vec<Hit> = Vec::new();
        for (.., h) in &self.hits {
            // Two places can do the same, as an arrow and a cross do: one stop, or
            // the keyboard would go round between them.
            if !matches!(h, Hit::Solid | Hit::Grip | Hit::Edge(_) | Hit::Page(_) | Hit::Found(_) | Hit::Clear | Hit::Minimize | Hit::Maximize | Hit::Close | Hit::Bar(_) | Hit::Away | Hit::Clip(_)) && !able.contains(h) {
                able.push(h.clone());
            }
        }
        if able.is_empty() {
            return;
        }
        let now = self.focus.as_ref().and_then(|f| able.iter().position(|h| h == f));
        let n = able.len();
        let i = match now {
            Some(i) => (i + if back { n - 1 } else { 1 }) % n,
            // Past the field at the top, which is always there.
            None => if back { n - 1 } else { 1.min(n - 1) },
        };
        self.focus = Some(able[i].clone());
        if let Some((r, view, _)) = self.hits.iter().find(|h| Some(&h.2) == self.focus.as_ref()) {
            if r.y < view.y + 8.0 {
                self.scroll.to = (self.scroll.to - (view.y + 40.0 - r.y)).max(0.0);
            } else if r.bottom() > view.bottom() - 8.0 {
                self.scroll.to = (self.scroll.to + r.bottom() - view.bottom() + 40.0).min((self.total - view.h).max(0.0));
            }
        }
    }
}
