//! What the pointer does.

use super::{App, Hit, filters};
use super::menus::Over;
use crate::features;
use crate::item::{Act, Mode};
use crate::launcher::{act, view};
use host::{Button, Cursor, Host};
use paint::canvas::Rect;
use std::time::{Duration, Instant};

impl App {
    pub fn hit(&self) -> Option<Hit> {
        let (x, y) = self.mouse?;
        self.hits.iter().rev().find(|h| h.0.contains(x, y)).map(|h| h.1.clone())
    }

    pub(super) fn moved(&mut self, x: f32, y: f32, host: &mut dyn Host) {
        let first = self.mouse.is_none();
        let before = self.hit();
        self.dirty |= before == Some(Hit::Plot);
        if let Some(held) = self.pressed.clone() {
            self.drag(&held, self.mouse.unwrap_or((x, y)), (x, y));
        }
        // The window may open under a pointer nobody is using.
        self.mouse_moved |= !first && self.mouse != Some((x, y));
        self.mouse = Some((x, y));
        let h = self.hit();
        if matches!(self.pressed, Some(Hit::Field)) {
            self.field.at = view::caret_at(self, x);
            self.dirty = true;
        }
        if h != before {
            self.dirty = true;
            if self.mouse_moved {
                match &h {
                    Some(Hit::Row(i)) => self.select(*i),
                    Some(Hit::Feature(i)) => self.over = Over::Features(*i),
                    Some(Hit::Option(i)) => {
                        if let Over::Actions(s, _) = &mut self.over {
                            *s = *i;
                        }
                    }
                    _ => {}
                }
            }
        }
        host.cursor(match h {
            Some(Hit::Field) => Cursor::Text,
            Some(Hit::Plot) => if self.pressed == Some(Hit::Plot) { Cursor::Grab } else { Cursor::Cross },
            _ if matches!(self.pressed, Some(Hit::Ruler(_))) => Cursor::Grab,
            Some(Hit::Solid) | None => Cursor::Arrow,
            _ => Cursor::Hand,
        });
    }

    fn drag(&mut self, held: &Hit, from: (f32, f32), to: (f32, f32)) {
        features::ALL.iter().for_each(|f| f.dragged(self, held, from, to));
    }

    pub(super) fn press(&mut self, b: Button, host: &mut dyn Host) {
        self.dirty = true;
        self.mouse_moved = true;
        let Some(h) = self.hit() else {
            if matches!(self.over, Over::None) {
                self.want_hide = true;
            }
            self.over = Over::None;
            return;
        };
        let twice = self.last_click.as_ref().is_some_and(|l| l.1 == h && l.0.elapsed() < Duration::from_millis(400));
        self.last_click = Some((Instant::now(), h.clone()));
        // A click beside a menu only closes it.
        let in_menu = matches!(h, Hit::Feature(_) | Hit::Option(_) | Hit::Yes | Hit::No | Hit::Solid);
        if !matches!(self.over, Over::None) && (!in_menu || !self.over_menu()) {
            self.over = Over::None;
            return;
        }
        match b {
            Button::Back | Button::Forward => return self.back(),
            Button::Right => {
                if let Hit::Row(i) = h {
                    self.select(i);
                    self.menu_of_actions();
                    let (x, y) = self.mouse.unwrap_or_default();
                    self.over_from = Rect { x, y, w: 4.0, h: 4.0 };
                }
                return;
            }
            Button::Middle => return,
            Button::Left => self.pressed = Some(h.clone()),
        }
        match h {
            Hit::Field => {
                let x = self.mouse.map_or(0.0, |m| m.0);
                self.field.at = view::caret_at(self, x);
                if twice {
                    self.field.select_word();
                } else if !self.mods.shift {
                    self.field.from = self.field.at;
                }
                self.blink = Instant::now();
            }
            Hit::Help => self.enter(if self.mode == Mode::Help { Mode::Home } else { Mode::Help }),
            Hit::Features => self.show_over(Over::Features(usize::MAX)),
            Hit::Row(i) => {
                self.select(i);
                self.run(0, host);
            }
            Hit::Opener(i) => {
                self.opener = Some(i);
                self.describe();
                self.run(0, host);
            }
            Hit::Tab(i) => self.set_tab(i),
            Hit::Chip(i) => {
                if i < self.filters.len() {
                    self.filters.remove(i);
                    self.changed();
                }
            }
            Hit::Filters => self.popup(filters::menu(self)),
            Hit::Act(i) => self.run(i, host),
            Hit::Feature(i) => self.enter_feature(i, host),
            Hit::Option(i) => self.choose(i, host),
            Hit::Yes => self.confirm(host),
            Hit::No => self.over = Over::None,
            Hit::Inside(i) => self.click_inside(i, twice, host),
            Hit::BrowseUp => self.up(),
            Hit::More => self.menu_of_actions(),
            Hit::Fact(i) => {
                if let Some(f) = self.details.as_ref().and_then(|d| d.facts.get(i)).cloned() {
                    act::run(self, Act::CopyStay(f.1), host);
                }
            }
            Hit::Do(i) => {
                if let Some(x) = self.doings.get(i).cloned() {
                    act::run(self, x, host);
                }
            }
            Hit::Plot | Hit::Ruler(_) => {
                let at = self.mouse.unwrap_or_default();
                self.drag(&h, at, at);
            }
            Hit::Solid => {}
        }
    }
}
