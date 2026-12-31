//! The popup: all of its state, and where keys, clicks and news come in.

pub mod act;
mod browser;
mod carry;
pub mod details;
pub mod filters;
pub mod hero;
pub mod home;
mod keys;
mod listing;
mod menus;
mod motion;
mod mouse;
mod picks;
pub mod resume;
pub mod rows;
mod search;
mod shown;
mod text;
pub mod view;
pub mod viewer;
mod world;
pub use browser::Browser;
pub use listing::Listing;
pub use menus::{Menu, Over};
pub use mouse::{Hit, Pointer};
pub use picks::Picks;
pub use world::World;

use crate::desk;
use crate::{extensions, rivals, tools};
use crate::item::*;
use crate::launcher::hero::Hero;
use crate::ui::doc::Reader;
use crate::ui::field::Field;
use crate::ui::kit::Kit;
use crate::ui::skin::{self, Skin};
use crate::ui::spring::Spring;
use crate::update::Auto;
use crate::work::{Wake, Work};
use engine::files::Facts;
use filters::Filter;
use host::{Button, Clip, Event, Host, Mods};
use paint::text::Fonts;
use std::time::Instant;

/// The launcher: what it knows, what is asked of it, what it shows and what it
/// is about to do. What belongs together is in parts of its own, so that code
/// can hold one of them while it changes another.
pub struct App {
    pub kit: Kit,
    pub world: World,
    pub tools: tools::State,
    pub extensions: extensions::State,
    pub auto: Auto,
    pub models: crate::models::Auto,
    /// Something large is done, so that memory can be given back.
    pub gives_back: bool,

    // ---- what is asked ----
    pub mode: Mode,
    pub field: Field,
    /// What narrows the list, shown before the text.
    pub filters: Vec<Filter>,
    pub tab: usize,
    pub tabs: Vec<String>,
    /// The word that led into this mode, to go back to.
    came: Option<String>,
    /// A word to be taken as it stands and not as the name of a tool.
    literal: String,

    // ---- what is shown ----
    pub list: Listing,
    pub picks: Picks,
    /// The wide card above the list, if there is one.
    pub hero: Option<Hero>,
    pub details: Option<Details>,
    pub facts: Option<(String, Option<Facts>)>,
    /// The place in that file which the search found.
    pub facts_at: Option<usize>,
    pub opener: Option<usize>,
    pub openers: Vec<usize>,
    pub browser: Option<Browser>,
    /// Tab was pressed on a folder that is still being read.
    go_in: bool,
    /// What is read in the details panel.
    pub reader: Reader,
    /// What is looked at closely.
    pub viewer: Option<viewer::Viewer>,
    pub menu: Menu,
    pub pointer: Pointer,
    /// The keys like Ctrl that are held.
    pub mods: Mods,
    /// What is being fetched, to say so.
    pub waits: Option<String>,
    pub say: Option<(String, Instant)>,

    // ---- how it looks and moves ----
    pub skin: Skin,
    pub blurs: bool,
    pub animate: bool,
    pub height: Spring,
    pub blink: Instant,
    pub caret_was: bool,
    last_frame: Option<Instant>,
    /// The first frame since the window opened is still to come.
    pub first: bool,
    /// Pixels for each logical one, when last drawn.
    pub scale: f32,
    /// How wide the button of the tools is.
    pub pill: f32,

    // ---- what is to happen next ----
    pub dirty: bool,
    pub want_hide: bool,
    /// How it was left, to carry on there.
    left: Option<resume::Left>,
    /// The row it was left on, looked for until something is pressed.
    back: Option<resume::Back>,
    /// Come back in this mode, with a text and something to say.
    pub want_show: Option<(Mode, String, Option<String>)>,
}

impl App {
    pub fn new(fonts: Fonts, wake: Wake) -> App {
        let mut a = App {
            kit: Kit::new(fonts, Work::new(wake)),
            world: World::load(),
            tools: tools::State::load(),
            extensions: extensions::State::default(),
            auto: Auto::default(),
            models: Default::default(),
            gives_back: false,
            mode: Mode::Home,
            field: Field::default(),
            filters: Vec::new(),
            tab: 0,
            tabs: Vec::new(),
            came: None,
            literal: String::new(),
            list: Listing::default(),
            picks: Picks::default(),
            hero: None,
            details: None,
            facts: None,
            facts_at: None,
            opener: None,
            openers: Vec::new(),
            browser: None,
            go_in: false,
            reader: Reader::default(),
            viewer: None,
            menu: Menu::default(),
            pointer: Pointer::default(),
            mods: Mods::default(),
            waits: None,
            say: None,
            skin: Skin::default(),
            blurs: false,
            animate: desk::system().animations(),
            height: Spring::new(0.0, 24.0),
            blink: Instant::now(),
            caret_was: true,
            last_frame: None,
            first: true,
            scale: 1.0,
            pill: 112.0,
            dirty: true,
            want_hide: false,
            left: None,
            back: None,
            want_show: None,
        };
        a.apply();
        a
    }

    /// The settings changed, here or in their file.
    pub fn reload(&mut self) {
        self.world.read_settings();
        self.apply();
        rivals::wanted::follow(&self.world.set);
        if !self.world.modes.iter().any(|m| m.mode == self.mode) && self.mode != Mode::Help {
            self.mode = Mode::Home;
        }
        self.rebuild(true);
    }

    fn apply(&mut self) {
        let s = &self.world.set;
        self.skin = Skin::new(s, self.blurs);
        self.skin.wear(&mut self.kit, s);
        self.animate = skin::moves(s);
        tools::ALL.iter().for_each(|f| f.settle(self));
        extensions::settle(self);
        self.dirty = true;
    }

    /// What the settings window asks to forget.
    pub fn forget(&mut self, what: &str) {
        match what {
            "copies" => self.tools.clipboard.clips.clear(),
            "habits" => {
                self.world.usage.clear();
                self.world.last_used = None;
            }
            _ => {}
        }
        self.rebuild(true);
    }

    /// Keep what was copied, if copies are to be kept.
    pub fn copied(&mut self, c: &Clip) {
        if self.world.has(Mode::Clipboard) {
            if let Some(id) = self.tools.clipboard.copied(c) {
                // While an idle memory limit is active, defer OCR until
                // Clipboard is actually opened so copying never spikes idle RAM.
                if self.mode == Mode::Clipboard || crate::prefs::memory_bytes(&self.world.set, "memory.idle").is_none() {
                    tools::clipboard::acts::ocr_clip(self, id);
                }
            }
        }
    }

    /// Read the settings again if their file changed.
    pub fn freshen(&mut self) {
        if self.world.settings_changed() {
            self.reload();
        }
    }

    /// Whether the desktop can blur what is behind the glass. The window asks
    /// for it as it is made, so this has to be known before.
    pub fn set_blurs(&mut self, blurs: bool) {
        if self.blurs != blurs {
            self.blurs = blurs;
            self.apply();
        }
    }

    pub fn handle(&mut self, e: Event, host: &mut dyn Host) {
        match e {
            Event::Key { key, letter, mods } => {
                self.mods = mods;
                self.pointer.moved = false;
                self.back = None;
                self.blink = Instant::now();
                self.dirty = true;
                self.key(key, letter, mods, host);
            }
            Event::Mods(m) => self.mods = m,
            Event::Move(x, y) => self.moved(x, y, host),
            Event::Leave => {
                self.pointer.at = None;
                self.dirty = true;
            }
            Event::Press(b) => {
                self.back = None;
                self.press(b, host);
            }
            Event::Release(Button::Left) => self.release(host),
            Event::Release(_) => {}
            Event::Scroll { dy, smooth, .. } => view::wheel(self, dy, smooth),
            // Files that are dragged somewhere else take the keyboard along.
            Event::Dismissed if self.pointer.dragging => {}
            Event::Dismissed => self.put_aside(),
            Event::Dragged(arrived) => self.dragged(arrived),
            // The launcher keeps its size.
            Event::Ready | Event::Frame | Event::Resized { .. } => {}
            Event::Copied(c) => {
                self.copied(&c);
                self.world.clip = Some(c);
                if self.mode == Mode::Clipboard {
                    self.rebuild(true);
                }
            }
            Event::WindowsChanged => {
                self.tools.windows.open = host.windows();
                if self.mode == Mode::Windows {
                    self.rebuild(true);
                }
            }
        }
    }

    pub fn finish(&mut self) {
        for d in self.kit.work.finished() {
            d(self);
            self.dirty = true;
        }
    }

    pub fn tell(&mut self, s: impl Into<String>) {
        self.say = Some((s.into(), Instant::now()));
        self.dirty = true;
    }
}
