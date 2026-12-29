//! The user's own links and texts, each under a word.

pub mod acts;
pub mod help;
pub mod list;
pub mod panel;
mod settings;
mod state;
pub use state::State;

use crate::control::{Group, ControlApp};
use crate::features::Feature;
use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Mode};
use crate::launcher::App;
use crate::launcher::rows::List;
use crate::load::Heap;
use crate::prefs::{Pref, prefs};
use crate::prefs::Kind::*;
use crate::ui::glyphs::Glyph;
use paint::canvas::Color;

pub const ABOUT: About = About {
    mode: Mode::Library,
    name: "Library",
    words: "snippets quicklinks bookmarks saved shortcuts texts links",
    glyph: Glyph::Star,
    color: Color::rgb(0xfacc15),
    key: 'l',
    hint: "A word, or a word and a text to keep",
    what: "Your own links and texts, by a word",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "library.words" "Keywords" "Typed before a space on the first page" Text("l, library"), "l, library, snippet";
};

pub struct Library;
impl Feature for Library {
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

    fn rows(&self, a: &App, q: &str) -> List {
        list::library(a, q)
    }

    fn bytes(&self, a: &App) -> usize {
        a.features.library.kept.heap()
    }

    fn settle(&self, a: &mut App) {
        a.features.library.kept = if a.has(Mode::Library) { engine::library::load() } else { Vec::new() };
    }

    fn empty(&self, _: &App, typed: bool) -> Option<&'static str> {
        (!typed).then_some("Type a word and a text to keep, such as “mail me@example.org”")
    }

    fn settings(&self, s: &ControlApp) -> Vec<Group> {
        s.shelf()
    }
}
