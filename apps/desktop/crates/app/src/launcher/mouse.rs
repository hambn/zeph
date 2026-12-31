//! What the pointer does.

use super::{App, filters};
use super::menus::Over;
use crate::item::{Act, Mode};
use crate::launcher::{act, view};
use crate::tools;
use host::{Button, Cursor, Host};
use paint::canvas::Rect;
use std::time::{Duration, Instant};

/// What a click lands on.
#[derive(Clone, PartialEq, Debug)]
pub enum Hit {
    Field,
    Help,
    Tools,
    Row(usize),
    Opener(usize),
    Tab(usize),
    /// A chip in the field, which goes when clicked.
    Chip(usize),
    /// The button that lists what a tool can filter by.
    Filters,
    Act(usize),
    Tool(usize),
    Option(usize),
    Yes,
    No,
    Inside(usize),
    BrowseUp,
    /// Something without an effect of its own, in front of what has one.
    Solid,
    /// One of the details' facts, copied when clicked.
    Fact(usize),
    /// The actions there was no room for.
    More,
    /// The drawing of a function, to drag about.
    Plot,
    /// Interactive OCR image canvas (crop / drag-select text boxes).
    OcrCanvas,
    /// Interactive live Speech-to-Text transcript stage (drag-select words).
    SttStage,
    /// The day drawn on one side of the clocks.
    Ruler(usize),
    /// A picture, to look at closely or to move about.
    Photo,
    /// Beside one that is looked at closely.
    Beside,
    /// How far a film is, by where it is clicked.
    Track,
    /// Something in `Pointer::doings`.
    Do(usize),
}

#[derive(Default)]
pub struct Pointer {
    pub at: Option<(f32, f32)>,
    /// It was moved by hand since the launcher opened, and no key pressed after.
    pub moved: bool,
    /// What can be clicked, the topmost last.
    pub hits: Vec<(Rect, Hit)>,
    /// What `Hit::Do` does.
    pub doings: Vec<Act>,
    /// What is held down on.
    pub pressed: Option<Hit>,
    /// Held down on files, which may be dragged away.
    pub held: Option<super::carry::Held>,
    /// They are on their way to another program.
    pub dragging: bool,
    last_click: Option<(Instant, Hit)>,
}

impl Pointer {
    /// Whatever was held no longer is.
    pub fn let_go(&mut self) {
        self.held = None;
        self.dragging = false;
        self.pressed = None;
    }

    /// What it is on.
    pub fn hit(&self) -> Option<Hit> {
        let (x, y) = self.at?;
        self.hits.iter().rev().find(|h| h.0.contains(x, y)).map(|h| h.1.clone())
    }
}

impl App {
    pub(super) fn moved(&mut self, x: f32, y: f32, host: &mut dyn Host) {
        if self.carries(x, y, host) {
            self.pointer.at = Some((x, y));
            return;
        }
        if self.moves_viewer(x, y) {
            self.pointer.at = Some((x, y));
            return host.cursor(Cursor::Grab);
        }
        let first = self.pointer.at.is_none();
        let before = self.pointer.hit();
        self.dirty |= before == Some(Hit::Plot);
        if let Some(held) = self.pointer.pressed.clone() {
            self.drag(&held, self.pointer.at.unwrap_or((x, y)), (x, y));
        }
        // The window may open under a pointer nobody is using.
        self.pointer.moved |= !first && self.pointer.at != Some((x, y));
        self.pointer.at = Some((x, y));
        let h = self.pointer.hit();
        if matches!(self.pointer.pressed, Some(Hit::Field)) {
            self.field.at = view::caret_at(self, x);
            self.dirty = true;
        }
        if h != before {
            self.dirty = true;
            if self.pointer.moved {
                match &h {
                    Some(Hit::Row(i)) => self.select(*i),
                    Some(Hit::Tool(i)) => self.menu.over = Over::Tools(*i),
                    Some(Hit::Option(i)) => {
                        if let Over::Actions(s, _) = &mut self.menu.over {
                            *s = *i;
                        }
                    }
                    _ => {}
                }
            }
        }
        host.cursor(match h {
            Some(Hit::Field) => Cursor::Text,
            Some(Hit::Plot) => if self.pointer.pressed == Some(Hit::Plot) { Cursor::Grab } else { Cursor::Cross },
            Some(Hit::OcrCanvas) if self.tools.ocr.reading() => Cursor::Text,
            Some(Hit::OcrCanvas) => Cursor::Cross,
            Some(Hit::SttStage) => Cursor::Text,
            _ if matches!(self.pointer.pressed, Some(Hit::Ruler(_))) => Cursor::Grab,
            Some(Hit::Solid | Hit::Beside) | None => Cursor::Arrow,
            _ => Cursor::Hand,
        });
    }

    fn drag(&mut self, held: &Hit, from: (f32, f32), to: (f32, f32)) {
        tools::ALL.iter().for_each(|f| f.dragged(self, held, from, to));
    }

    pub(super) fn press(&mut self, b: Button, host: &mut dyn Host) {
        self.dirty = true;
        self.pointer.moved = true;
        let Some(h) = self.pointer.hit() else {
            if matches!(self.menu.over, Over::None) {
                self.put_aside();
            }
            self.menu.over = Over::None;
            return;
        };
        let twice = self.pointer.last_click.as_ref().is_some_and(|l| l.1 == h && l.0.elapsed() < Duration::from_millis(400));
        self.pointer.last_click = Some((Instant::now(), h.clone()));
        // A click beside a menu only closes it.
        let in_menu = matches!(h, Hit::Tool(_) | Hit::Option(_) | Hit::Yes | Hit::No | Hit::Solid);
        if !matches!(self.menu.over, Over::None) && (!in_menu || !self.over_menu()) {
            self.menu.over = Over::None;
            return;
        }
        match b {
            Button::Back | Button::Forward => return self.back(),
            Button::Right => {
                if let Hit::Row(i) = h {
                    if !self.is_picked(i) {
                        self.unpick();
                    }
                    self.select(i);
                    self.menu_of_actions();
                    let (x, y) = self.pointer.at.unwrap_or_default();
                    self.menu.from = Rect { x, y, w: 4.0, h: 4.0 };
                } else if h == Hit::Photo {
                    self.menu_of_actions();
                }
                return;
            }
            Button::Middle => return,
            Button::Left => self.pointer.pressed = Some(h.clone()),
        }
        if let Hit::Row(i) = h && (self.mods.ctrl || self.mods.shift) {
            let picked = if self.mods.shift { self.pick_to(i) } else { self.pick(i) };
            // Nothing opens while files are being picked.
            if picked || !self.picks.items.is_empty() {
                return self.select(i);
            }
        }
        if h == Hit::Photo && self.grips_viewer(twice) {
            return;
        }
        if self.mods.ctrl || self.mods.shift || !self.holds(&h, twice) {
            self.click(h, twice, host);
        }
    }

    pub(super) fn click(&mut self, h: Hit, twice: bool, host: &mut dyn Host) {
        match h {
            Hit::Field => {
                let x = self.pointer.at.map_or(0.0, |m| m.0);
                self.field.at = view::caret_at(self, x);
                if twice {
                    self.field.select_word();
                } else if !self.mods.shift {
                    self.field.from = self.field.at;
                }
                self.blink = Instant::now();
            }
            Hit::Help => self.enter(if self.mode == Mode::Help { Mode::Home } else { Mode::Help }),
            Hit::Tools => self.show_over(Over::Tools(usize::MAX)),
            Hit::Row(i) => {
                if !self.is_picked(i) {
                    self.unpick();
                }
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
            Hit::Tool(i) => self.enter_tool(i, host),
            Hit::Option(i) => self.choose(i, host),
            Hit::Yes => self.confirm(host),
            Hit::No => self.menu.over = Over::None,
            Hit::Inside(i) => self.click_inside(i, twice, host),
            Hit::BrowseUp => self.up(),
            Hit::More => self.menu_of_actions(),
            Hit::Fact(i) => {
                if let Some(f) = self.details.as_ref().and_then(|d| d.facts.get(i)).cloned() {
                    act::run(self, Act::CopyStay(f.1), host);
                }
            }
            Hit::Do(i) => {
                if let Some(x) = self.pointer.doings.get(i).cloned() {
                    act::run(self, x, host);
                }
            }
            Hit::Photo => self.click_viewer(twice),
            Hit::Beside => self.back(),
            Hit::Track => self.seek_viewer(),
            Hit::Plot | Hit::Ruler(_) | Hit::OcrCanvas | Hit::SttStage => {
                let at = self.pointer.at.unwrap_or_default();
                self.drag(&h, at, at);
            }
            Hit::Solid => {}
        }
    }
}
