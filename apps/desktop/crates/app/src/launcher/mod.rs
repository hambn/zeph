//! Everything the launcher knows, and what keys and clicks do to it.

pub mod act;
mod browser;
pub mod details;
pub mod filters;
pub mod hero;
pub mod home;
mod keys;
mod listing;
mod menus;
mod motion;
mod mouse;
pub mod rows;
mod search;
mod shown;
mod text;
pub mod view;
pub use browser::Browser;
pub use menus::Over;

use crate::{desk, prefs};
use crate::{extensions, tools};
use crate::item::*;
use crate::launcher::hero::Hero;
use crate::ui::doc::Reader;
use crate::ui::field::Field;
use crate::ui::kit::Kit;
use crate::ui::skin::{self, Skin};
use crate::ui::spring::Spring;
use crate::work::{Wake, Work};
use engine::apps::{self, App as Program};
use engine::files::{self, Facts, Item};
use engine::settings::{self, Settings};
use engine::time;
use engine::usage::Usage;
use filters::Filter;
use host::{Button, Clip, Event, Host, Mods};
use paint::canvas::Rect;
use paint::text::Fonts;
use view::Spot;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::{Instant, SystemTime};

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
    /// The day drawn on one side of the clocks.
    Ruler(usize),
    /// Something in `App::doings`.
    Do(usize),
}

pub struct App {
    pub kit: Kit,
    pub apps: Vec<Program>,
    pub names: Vec<rows::Names>,
    stamp: Option<SystemTime>,
    pub usage: Usage,
    /// What was used last, and when, to learn what follows what.
    pub last_used: Option<(String, u64)>,
    /// How often the window was opened since the start.
    pub opened: usize,
    pub set: Settings,
    set_stamp: Option<SystemTime>,
    /// The tools that are turned on.
    pub modes: Vec<&'static About>,
    pub skin: Skin,
    pub zone: time::Zone,
    pub places: Vec<files::Place>,
    /// Files opened lately, and when.
    pub recent: Vec<(Item, u64)>,
    /// The newest thing among the downloads.
    pub download: Option<(Item, u64)>,
    pub windows: Vec<host::Window>,

    pub mode: Mode,
    pub field: Field,
    pub rows: Vec<Row>,
    /// Headings, by the row they come before.
    pub heads: Vec<(usize, String)>,
    /// Where each row is, from the top left of the list, and how tall they
    /// are together.
    pub spots: Vec<Spot>,
    pub parts: home::Parts,
    pub total: f32,
    pub sel: usize,
    pub tab: usize,
    pub tabs: Vec<String>,
    pub found: Vec<Item>,
    /// What narrows the list, shown before the text.
    pub filters: Vec<Filter>,
    pub turn: Arc<AtomicU64>,
    /// What the files in `found` were found for.
    pub found_for: String,
    pub details: Option<Details>,
    pub facts: Option<(String, Option<Facts>)>,
    pub opener: Option<usize>,
    pub openers: Vec<usize>,
    pub browser: Option<Browser>,
    /// Tab was pressed on a folder that is still being read.
    go_in: bool,

    pub tools: tools::State,
    pub extensions: extensions::State,
    /// What is being fetched, to say so.
    pub waits: Option<String>,
    /// Something on this machine can read aloud.
    pub speaks: bool,
    /// What is read in the details panel.
    pub reader: Reader,
    /// What `Hit::Do` does.
    pub doings: Vec<Act>,
    /// Come back in this mode, with a text and something to say.
    pub want_show: Option<(Mode, String, Option<String>)>,

    /// The word that led into this mode, to go back to.
    came: Option<String>,
    /// A word to be taken as it stands and not as the name of a tool.
    literal: String,

    pub over: Over,
    /// What to draw while a menu closes.
    pub shade: Over,
    /// What was pressed, which grows into the menu.
    pub over_from: Rect,
    /// The wide card above the list, if there is one.
    pub hero: Option<Hero>,
    /// What an open menu offers, and whether these are the actions of the
    /// selected row.
    pub choices: Vec<Action>,
    pub own: bool,
    pub menu: Spring,
    pub height: Spring,
    pub scroll: Spring,
    pub sel_y: Spring,
    pub sel_x: Spring,
    pub sel_w: Spring,
    pub sel_h: Spring,
    pub bar_until: Option<Instant>,
    caret_was: bool,
    pub say: Option<(String, Instant)>,

    pub hits: Vec<(Rect, Hit)>,
    pub mouse: Option<(f32, f32)>,
    pub mouse_moved: bool,
    pub pressed: Option<Hit>,
    last_click: Option<(Instant, Hit)>,
    pub mods: Mods,
    pub clip: Option<Clip>,

    pub blink: Instant,
    last_frame: Option<Instant>,
    pub dirty: bool,
    pub want_hide: bool,
    pub blurs: bool,
    pub animate: bool,
    pub shown_at: Instant,
    /// The first frame since the window opened is still to come.
    pub first: bool,
    /// Pixels for each logical one, when last drawn.
    pub scale: f32,
    /// How wide the button of the tools is.
    pub pill: f32,
}

impl App {
    pub fn new(fonts: Fonts, wake: Wake) -> App {
        let set = Settings::load();
        let mut a = App {
            kit: Kit::new(fonts, Work::new(wake)),
            apps: Vec::new(),
            names: Vec::new(),
            stamp: None,
            usage: Usage::load(),
            last_used: None,
            opened: 0,
            modes: prefs::modes(&set),
            set,
            set_stamp: settings::stamp(),
            skin: Skin::default(),
            zone: time::Zone::local(),
            places: files::places(),
            recent: files::recent(40),
            download: None,
            windows: Vec::new(),
            mode: Mode::Home,
            field: Field::default(),
            rows: Vec::new(),
            heads: Vec::new(),
            spots: Vec::new(),
            parts: home::Parts::default(),
            total: 0.0,
            sel: 0,
            tab: 0,
            tabs: Vec::new(),
            found: Vec::new(),
            filters: Vec::new(),
            turn: Arc::default(),
            found_for: String::new(),
            details: None,
            facts: None,
            opener: None,
            openers: Vec::new(),
            browser: None,
            go_in: false,
            tools: tools::State::load(),
            extensions: extensions::State::default(),
            waits: None,
            speaks: false,
            reader: Default::default(),
            doings: Vec::new(),
            want_show: None,
            came: None,
            literal: String::new(),
            over: Over::None,
            shade: Over::None,
            over_from: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
            hero: None,
            choices: Vec::new(),
            own: false,
            menu: Spring::new(0.0, 24.0),
            height: Spring::new(0.0, 24.0),
            scroll: Spring::new(0.0, 26.0),
            sel_y: Spring::new(0.0, 42.0),
            sel_x: Spring::new(0.0, 42.0),
            sel_w: Spring::new(0.0, 42.0),
            sel_h: Spring::new(0.0, 42.0),
            bar_until: None,
            caret_was: true,
            say: None,
            hits: Vec::new(),
            mouse: None,
            mouse_moved: false,
            pressed: None,
            last_click: None,
            mods: Mods::default(),
            clip: None,
            blink: Instant::now(),
            last_frame: None,
            dirty: true,
            want_hide: false,
            blurs: false,
            animate: desk::system().animations(),
            shown_at: Instant::now(),
            first: true,
            scale: 1.0,
            pill: 112.0,
        };
        a.load_apps();
        a.apply();
        a
    }

    /// The settings changed, here or in their file.
    pub fn reload(&mut self) {
        self.set = Settings::load();
        self.set_stamp = settings::stamp();
        self.apply();
        if !self.modes.iter().any(|m| m.mode == self.mode) && self.mode != Mode::Help {
            self.mode = Mode::Home;
        }
        self.rebuild(true);
    }

    fn apply(&mut self) {
        let s = &self.set;
        self.modes = prefs::modes(s);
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
                self.usage.clear();
                self.last_used = None;
            }
            _ => {}
        }
        self.rebuild(true);
    }

    /// Keep what was copied, if copies are to be kept.
    pub fn copied(&mut self, c: &Clip) {
        if self.has(Mode::Clipboard) {
            self.tools.clipboard.copied(c);
        }
    }

    pub fn has(&self, m: Mode) -> bool {
        self.modes.iter().any(|x| x.mode == m)
    }

    fn load_apps(&mut self) {
        self.stamp = apps::stamp();
        self.apps = apps::load();
        self.names = self.apps.iter().map(rows::Names::of).collect();
    }

    /// Read the settings again if their file changed.
    pub fn freshen(&mut self) {
        if settings::stamp() != self.set_stamp {
            self.reload();
        }
    }

    /// Whether it waits in the background while its window is closed.
    pub fn stays(&self) -> bool {
        self.set.get("launcher.stay") != Some("no")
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
                self.mouse_moved = false;
                self.blink = Instant::now();
                self.dirty = true;
                self.key(key, letter, mods, host);
            }
            Event::Mods(m) => self.mods = m,
            Event::Move(x, y) => self.moved(x, y, host),
            Event::Leave => {
                self.mouse = None;
                self.dirty = true;
            }
            Event::Press(b) => self.press(b, host),
            Event::Release(Button::Left) => {
                self.pressed = None;
                self.dirty = true;
            }
            Event::Release(_) => {}
            Event::Scroll { dy, smooth, .. } => view::wheel(self, dy, smooth),
            Event::Dismissed => self.want_hide = true,
            // The launcher keeps its size.
            Event::Ready | Event::Frame | Event::Resized { .. } => {}
            Event::Copied(c) => {
                self.copied(&c);
                self.clip = Some(c);
                if self.mode == Mode::Clipboard {
                    self.rebuild(true);
                }
            }
            Event::WindowsChanged => {
                self.windows = host.windows();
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
