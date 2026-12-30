//! Lock, sleep, restart and shut down.

pub mod acts;
pub mod help;
pub mod list;
pub mod panel;
pub mod power;
mod state;
pub use state::State;

use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Mode};
use crate::launcher::App;
use crate::launcher::rows::{List, flat};
use crate::prefs::{Pref, prefs};
use crate::prefs::Kind::*;
use crate::tools::Tool;
use crate::ui::glyphs::Glyph;
use paint::canvas::Color;

pub const ABOUT: About = About {
    mode: Mode::Session,
    name: "Session",
    words: "power shutdown restart sleep lock logout system",
    glyph: Glyph::Power,
    color: Color::rgb(0xff7a7a),
    key: 'q',
    hint: "Lock, sleep, restart and more",
    what: "Lock, sleep, restart, shut down",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "session.words" "Keywords" "Typed before a space on the first page" Text("q, session"), "q, session";
};

pub struct Session;
impl Tool for Session {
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

    fn resumes(&self) -> bool {
        false
    }

    fn rows(&self, a: &App, q: &str) -> List {
        flat(list::session(a, q))
    }

    fn shown(&self, a: &mut App) {
        a.ask_able();
    }
}
