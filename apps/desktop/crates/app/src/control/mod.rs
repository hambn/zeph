//! The app: a window of its own, in a process of its own, so that the launcher
//! carries none of it. It writes the settings and tells the launcher to
//! read them again.

mod act;
mod carry;
mod change;
mod find;
mod jobs;
mod keys;
mod models;
mod motion;
mod mouse;
mod nav;
mod newer;
mod pages;
mod parts;
mod record;
mod scroll;
#[cfg(test)]
mod tests;
mod text;
pub mod view;
pub mod watch;
pub use find::Found;
pub use newer::{Commits, News};
pub use parts::{Anywhere, Below, Button, CMDS, Control, Do, Drag, Facts, Group, Hit, Menu, Nav, Record, Row, Scrolls, Wish};

use crate::tools::session;
use crate::{desk, help};
use crate::item::{Act, Mode};
use crate::rivals::Keys;
use crate::here::{FRAMED, setup};
use crate::prefs::{self, Page};
use crate::ui::doc::{Block, Reader};
use crate::ui::field::Field;
use crate::ui::kit::Kit;
use crate::ui::skin::{self, Skin};
use crate::ui::spring::Spring;
use crate::work::{Wake, Work};
use engine::net::releases::Release;
use engine::{clips, dirs, folders, usage};
use engine::extend::{self, Extension};
use engine::library::{self, Kept};
use engine::models::{Change, Model, Remote};
use engine::settings::Settings;
use host::{Button as Mouse, Clip, Cursor, Event, Mods};
use host::system::Figures;
use jobs::Told;
use pages::load::weigh;
use paint::canvas::Rect;
use paint::picture::Picture;
use paint::text::Fonts;
use watch::Watch;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

pub struct ControlApp {
    pub kit: Kit,
    pub set: Settings,
    pub pages: Vec<Page>,
    pub nav: Vec<Nav>,
    pub at: Nav,
    /// Where a part of the left side begins, and its name.
    pub parts: Vec<(usize, &'static str)>,
    pub skin: Skin,
    blurs: bool,
    pub animate: bool,

    pub mouse: Option<(f32, f32)>,
    /// Where something is, what part of it shows, and what it is.
    pub hits: Vec<(Rect, Rect, Hit)>,
    /// Chosen with Tab.
    pub focus: Option<Hit>,
    pub scroll: Spring,
    pub total: f32,
    /// How the tool works is read in place of its settings.
    pub guide: bool,
    pub reader: Reader,
    pub doc: Option<(Mode, Rc<Vec<Block>>)>,
    /// What `Hit::Read` does.
    pub reads: Vec<Act>,
    pub side: Spring,
    pub side_total: f32,
    /// Every switch and slider that was drawn, by name.
    pub turns: HashMap<String, Spring>,
    pub menu: Option<Menu>,
    /// The menu that is still seen while it closes.
    pub shade: Option<Menu>,
    /// The first line that shows of a long menu.
    pub first: usize,
    pub from: Rect,
    pub grow: Spring,

    pub find: Field,
    /// What the guides say, while something is searched for.
    guides: Vec<find::Guide>,
    /// What of a search is open, and whether the page has still to come to it.
    pub chosen: Option<Found>,
    pub seek: bool,
    /// The text that is being typed, by the name of its setting.
    pub typing: Option<String>,
    pub field: Field,
    /// Texts that are not settings.
    pub drafts: HashMap<String, String>,
    clip: String,
    typed: Instant,

    pub good: Vec<(Extension, Option<Rc<Picture>>)>,
    pub bad: Vec<(String, String)>,
    pub library: Vec<Kept>,
    pub facts: Facts,
    /// What was published, and what is new where the source came from.
    pub news: News<Release>,
    pub built: News<Commits>,
    /// The OCR, STT and TTS models, and whether each is here; the ones to
    /// begin with, and what is newer.
    pub models: Vec<(Model, bool)>,
    installed_bytes: std::collections::HashMap<(String,String),u64>,
    pub best: Vec<String>,
    pub stt_models: Vec<(Model, bool)>,
    pub stt_best: Vec<String>,
    pub tts_models: Vec<(Model, bool)>,
    pub tts_best: Vec<String>,
    pub fresh: News<Vec<Change>>,
    getting: Option<models::Getting>,
    /// Discover filters and results.
    pub browse_results: Vec<Remote>,
    pub browse_detail: Option<(String, String)>,
    pub browse_busy: bool,
    pub browse_error: Option<String>,
    pub browse_searched: bool,
    pub watch: Watch,
    /// The other launchers that run, and what they take.
    others: Vec<(String, Figures)>,
    looked: Option<Instant>,
    looking: bool,
    pub keys: Keys,
    pub record: Option<Record>,
    pub face: Option<Rc<Picture>>,
    pub busy: Option<&'static str>,
    installed: bool,
    /// Whether this computer can sleep and hibernate.
    session: session::State,

    pub say: Option<(String, Instant)>,
    done: (Sender<Told>, Receiver<Told>),
    wake: Wake,
    last_frame: Option<Instant>,
    pub dirty: bool,
    pub want_close: bool,
    /// A newer version is in place, and the window is to go on in it.
    pub renewed: bool,
    /// The launcher is to be opened.
    pub want_launcher: bool,
    /// Everything is to be removed once the window is gone.
    pub want_erase: bool,
    pub want_window: Option<Wish>,
    /// Where the glass of the window stands, and how large it is.
    pub panel: Rect,
    /// It fills the screen or a side of it, so it has no corners or shadow.
    pub full: bool,
    pub maximized: bool,
    /// When the top of the window was last taken.
    gripped: Option<Instant>,
    pub want_copy: Option<String>,
    pub cursor: Cursor,
    /// The button that is held down on; it acts when let go there.
    pub pressed: Option<(Hit, Rect)>,
    pub drag: Option<Drag>,
    /// The keys that are held.
    held: Mods,
    /// The last press on a text: when, where, and how many in a row.
    clicked: Option<(Instant, f32, f32, u32)>,
    /// How far the typed text has moved to the left to show the caret.
    pub slid: f32,
    /// Which answer to a question has the keyboard: the one that does it.
    pub answer: bool,
    /// The pages that were left, and those that were gone back from.
    pub behind: Vec<(Nav, bool)>,
    ahead: Vec<(Nav, bool)>,
    /// The size of the window when it does not fill anything.
    pub floating: (u32, u32),
}

pub const FIND: &str = "find";
/// How many lines of a menu show at once.
pub const MENU_ROWS: usize = 12;
/// The size of what is typed.
pub const TYPE: f32 = 13.5;
/// Where the text begins in the search field and in the others.
pub const INSET: (f32, f32) = (32.0, 10.0);

impl ControlApp {
    pub fn new(fonts: Fonts, wake: Wake) -> ControlApp {
        let pages = prefs::pages();
        // The first page, then how it looks, then the tools.
        let tools = pages.iter().position(|p| p.mode.is_some()).unwrap_or(pages.len());
        let mut nav = vec![Nav::Setup, Nav::Prefs(0), Nav::Shortcuts];
        nav.extend((1..pages.len()).map(Nav::Prefs));
        let models_at = nav.len();
        nav.extend([Nav::Installed, Nav::Browse, Nav::Storage]);
        let parts = vec![(3, "Appearance"), (tools + 2, "Tools"), (models_at, "Models"), (nav.len(), "System")];
        nav.extend([Nav::Extensions, Nav::Load, Nav::Data, Nav::Update, Nav::Changed, Nav::About]);
        let _ = prefs::FAMILIES.set(fonts.families());
        let mut a = ControlApp {
            kit: Kit::new(fonts, Work::new(wake.clone())),
            set: Settings::load(),
            pages,
            nav,
            at: Nav::Setup,
            parts,
            skin: Skin::default(),
            blurs: false,
            animate: true,
            mouse: None,
            hits: Vec::new(),
            focus: None,
            scroll: Spring::new(0.0, 26.0),
            total: 0.0,
            guide: false,
            reader: Default::default(),
            doc: None,
            reads: Vec::new(),
            side: Spring::new(0.0, 26.0),
            side_total: 0.0,
            turns: HashMap::new(),
            menu: None,
            shade: None,
            first: 0,
            from: paint::canvas::rect(0.0, 0.0, 0.0, 0.0),
            grow: Spring::new(0.0, 24.0),
            find: Field::default(),
            guides: Vec::new(),
            chosen: None,
            seek: false,
            typing: None,
            field: Field::default(),
            drafts: HashMap::new(),
            clip: String::new(),
            typed: Instant::now(),
            good: Vec::new(),
            bad: Vec::new(),
            library: Vec::new(),
            facts: Facts::default(),
            news: News::Unasked,
            built: News::Unasked,
            models: Vec::new(),
            best: Vec::new(),
            installed_bytes:Default::default(),
            stt_models: Vec::new(),
            stt_best: Vec::new(),
            tts_models: Vec::new(),
            tts_best: Vec::new(),
            fresh: News::Unasked,
            getting: None,
            browse_results: engine::models::browse::curated_extra("All"),
            browse_detail: None,
            browse_busy: false,
            browse_error: None,
            browse_searched: false,
            watch: Watch::default(),
            others: Vec::new(),
            looked: None,
            looking: false,
            keys: Keys::default(),
            record: None,
            face: Picture::decode(setup::ICON.as_bytes(), 72).map(Rc::new),
            busy: None,
            installed: false,
            session: Default::default(),
            say: None,
            done: channel(),
            wake,
            last_frame: None,
            dirty: true,
            want_close: false,
            renewed: false,
            want_launcher: false,
            want_erase: false,
            want_window: None,
            panel: view::PANEL,
            full: false,
            maximized: false,
            gripped: None,
            want_copy: None,
            cursor: Cursor::Arrow,
            pressed: None,
            drag: None,
            held: Mods::default(),
            clicked: None,
            slid: 0.0,
            answer: false,
            behind: Vec::new(),
            ahead: Vec::new(),
            floating: (view::PANEL.w as u32, view::PANEL.h as u32),
        };
        a.apply();
        // Asked at once, so that it is known before any page shows it.
        a.aside(|| {
            let able = desk::system().able();
            Box::new(move |a: &mut ControlApp| a.session.able = Some(able))
        });
        a
    }

    /// Whether the desktop can blur what is behind.
    pub fn set_blurs(&mut self, on: bool) {
        self.blurs = on;
        self.apply();
    }

    fn apply(&mut self) {
        self.skin = Skin::new(&self.set, self.blurs);
        // A window with this much in it needs its corners.
        self.skin.radius = self.skin.radius.min(26.0);
        self.skin.wear(&mut self.kit, &self.set);
        self.animate = skin::moves(&self.set);
        self.dirty = true;
    }

    /// The tool this page is about.
    pub fn tool(&self) -> Option<Mode> {
        match self.at {
            Nav::Prefs(i) => self.pages[i].mode,
            _ => None,
        }
    }

    /// What is read about it, if that is what is open.
    pub fn read(&mut self) -> Option<(Mode, Rc<Vec<Block>>)> {
        let m = self.tool().filter(|_| self.guide)?;
        if self.doc.as_ref().is_none_or(|d| d.0 != m) {
            let on = m.about().is_none_or(|a| self.on(&prefs::switch(a)));
            let mut page = help::page(&self.set, on, m);
            // The window says the name already.
            if let Some(i) = page.iter().position(|b| matches!(b, Block::Title(..))) {
                page.remove(i);
            }
            self.doc = Some((m, Rc::new(page)));
        }
        self.doc.clone()
    }

    pub(crate) fn look_up(&mut self) {
        let (good, bad) = extend::all();
        let picture = |e: &Extension| {
            let p = e.picture();
            std::fs::read(Some(&p).filter(|p| Path::new(p).is_absolute())?).ok().and_then(|d| Picture::decode(&d, 64)).map(Rc::new)
        };
        self.good = good.into_iter().map(|e| (picture(&e), e)).map(|(p, e)| (e, p)).collect();
        self.bad = bad;
        self.library = library::load();
    }

    fn check_facts(&mut self) {
        self.look_at_models();
        let copies = clips::Clips::load().list.len();
        let cache = weigh(&dirs::cache());
        // One kind of model may be in a folder of its own.
        let (models, ocr) = (folders::now(folders::MODELS), folders::now(folders::OCR));
        let apart = if ocr.starts_with(&models) { 0 } else { weigh(&ocr) };
        self.facts = Facts {
            installed: setup::installed(),
            package: setup::package(),
            other: setup::other_build(),
            login: setup::at_login(),
            stay: self.set.get("launcher.stay") != Some("no"),
            memory: watch::memory(),
            cache,
            program: std::fs::metadata(setup::installer()).map_or(0, |m| m.len()),
            kept: weigh(&dirs::state()).saturating_sub(cache) + weigh(&engine::settings::folder()),
            models: weigh(&models) + apart,
            copies,
            habits: !usage::Usage::load().is_empty(),
            source: std::fs::read_to_string(engine::settings::source()).ok().map(|p| PathBuf::from(p.trim())).filter(|p| p.join("Cargo.toml").is_file()),
        };
    }

    /// What is searched for, in small letters.
    pub fn sought(&self) -> String {
        let t = if self.typing.as_deref() == Some(FIND) { &self.field.text } else { &self.find.text };
        t.trim().to_lowercase()
    }

    pub fn tell(&mut self, t: impl Into<String>) {
        self.say = Some((t.into(), Instant::now()));
        self.dirty = true;
    }

    pub fn handle(&mut self, e: Event) {
        if self.recorded(&e) {
            return;
        }
        match e {
            Event::Dismissed => self.want_close = true,
            Event::Move(x, y) => self.moved(x, y),
            // Also when the desktop takes the pointer to move the window.
            Event::Leave => {
                self.mouse = None;
                self.pressed = None;
                self.drag = None;
                self.dirty = true;
            }
            Event::Press(Mouse::Left) => self.down(),
            Event::Release(Mouse::Left) => self.up(),
            Event::Press(Mouse::Right) => self.context(),
            Event::Press(Mouse::Back) => self.travel(false),
            Event::Press(Mouse::Forward) => self.travel(true),
            Event::Mods(m) => self.held = m,
            Event::Scroll { dy, smooth, .. } => self.scrolled(dy, smooth),
            Event::Copied(Clip::Text(t)) => self.clip = t,
            Event::Key { key, letter, mods } => {
                self.held = mods;
                self.key(key, letter, mods);
            }
            Event::Ready => self.dirty = true,
            Event::Resized { w, h, full, maximized } => self.resized(w, h, full, maximized),
            _ => {}
        }
    }

    /// Lay everything out again for a window of another size.
    pub fn resized(&mut self, w: u32, h: u32, full: bool, maximized: bool) {
        let at = if full { (0.0, 0.0) } else { (view::PANEL.x, view::PANEL.y) };
        self.panel = paint::canvas::rect(at.0, at.1, w as f32, h as f32);
        (self.full, self.maximized) = (full, maximized);
        // A menu grew out of a place that has moved.
        self.menu = None;
        self.hits.clear();
        self.mouse = None;
        self.pressed = None;
        self.drag = None;
        // Without a frame of ours, only a window that fills the screen is not
        // at its own size.
        if !(full && !FRAMED || maximized) {
            self.floating = (w, h);
        }
        self.dirty = true;
    }

    pub fn close(&mut self) {
        self.settle();
    }
}
