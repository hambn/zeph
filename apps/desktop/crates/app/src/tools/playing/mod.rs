//! Playing: what plays or is heard, its controls, and how loud each is.
//!
//! - `kind`    music, video, podcast, call or other sound
//! - `players` who plays, asked off the drawing thread
//! - `list`    the rows, the chips, the first page
//! - `panel`   cover, progress and actions of the chosen one
//! - `acts`    what a key or a click does
//! - `help`    its page in the help

pub mod acts;
pub mod help;
mod kind;
pub mod list;
pub mod panel;
mod players;
pub use kind::{TABS, kind, program};
pub use players::State;

use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Mode, Row};
use crate::launcher::App;
use crate::launcher::rows::{List, flat};
use crate::load::Heap;
use crate::prefs::{Pref, prefs};
use crate::prefs::Kind::*;
use crate::tools::Tool;
use crate::ui::glyphs::Glyph;
use paint::canvas::Color;

pub const ABOUT: About = About {
    mode: Mode::Playing,
    name: "Playing",
    words: "media music video player song film podcast sound volume play pause next",
    glyph: Glyph::Screen,
    color: Color::rgb(0xff6b6b),
    key: 'n',
    hint: "Search what is playing",
    what: "Music, videos and calls: their controls, and how loud each is",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "playing.words" "Keywords" "Typed before a space on the first page" Text("n, playing, video"), "n, playing, media, music, video, sound";
    "playing.covers" "Covers from the internet" "Some players only give an address for them" Switch, "yes";
    "playing.sounds" "Other programs with sound" "Games and calls that are heard, or that use the microphone, and how loud each is" Switch, "yes";
};

pub struct Playing;
impl Tool for Playing {
    fn about(&self) -> &'static About {
        &ABOUT
    }

    fn prefs(&self) -> &'static [Pref] {
        PREFS
    }

    fn page(&self) -> &'static Page {
        &help::PAGE
    }

    fn scenes(&self) -> &'static [Scene] {
        help::SCENES
    }

    fn tabs(&self, a: &App) -> Vec<String> {
        list::tabs_of(a)
    }

    fn resumes(&self) -> bool {
        false
    }

    fn rows(&self, a: &App, q: &str) -> List {
        flat(list::rows(a, q))
    }

    fn answer(&self, a: &App, text: &str, out: &mut Vec<Row>) {
        list::answer(a, text, out);
    }

    fn bytes(&self, a: &App) -> usize {
        a.tools.playing.list.iter().map(|p| size_of_val(p) + p.title.heap() + p.artist.heap() + p.album.heap() + p.art.heap()).sum()
    }

    fn enter(&self, a: &mut App) {
        a.ask_players();
    }

    fn empty(&self, a: &App, typed: bool) -> Option<&'static str> {
        (!typed).then(|| list::empty(a.tab))
    }

    fn shown(&self, a: &mut App) {
        let home_card = crate::prefs::on(&a.world.set, "home.ideas") && !crate::prefs::off(&a.world.set, "home.from", "What is playing");
        if a.world.has(Mode::Playing) && (a.mode == Mode::Playing || home_card) {
            a.ask_players();
        }
    }

    fn forget(&self, a: &mut App) {
        a.tools.playing.list = Vec::new();
    }

    fn beat(&self) -> Option<u32> {
        Some(1000)
    }
}
