//! What a word means.

pub mod help;
pub mod list;
pub mod panel;
mod state;
pub use state::State;

use crate::desk;
use crate::features::Feature;
use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Details, Mode, Row};
use crate::launcher::App;
use crate::launcher::rows::List;
use crate::load::Heap;
use crate::prefs::{Pref, prefs};
use crate::prefs::Kind::*;
use crate::ui::glyphs::Glyph;
use paint::canvas::Color;

pub const ABOUT: About = About {
    mode: Mode::Dictionary,
    name: "Dictionary",
    words: "define definition meaning word",
    glyph: Glyph::Book,
    color: Color::rgb(0xff8a65),
    key: 'd',
    hint: "Look up a word",
    what: "Meanings, sound and origin",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "dictionary.words" "Keywords" "Typed before a space on the first page" Text("d, dictionary, define"), "d, dictionary, define, dict";
    "dictionary.source" "Source" "Wiktionary knows the most words; Free Dictionary adds how they sound and synonyms. Both fills in what one lacks" Choice(&["Both", "Wiktionary", "Free Dictionary"]), "Both";
};

pub struct Dictionary;
impl Feature for Dictionary {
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
        list::dictionary(a, q)
    }

    fn answer(&self, a: &App, text: &str, out: &mut Vec<Row>) {
        list::answer(a, text, out);
    }

    fn bytes(&self, a: &App) -> usize {
        a.features.dictionary.words.heap()
    }

    fn enter(&self, a: &mut App) {
        a.speaks = desk::system().speaks();
    }

    fn typed(&self, a: &mut App, text: &str) {
        if a.mode == Mode::Dictionary {
            a.recall(text);
        } else if let Some(w) = text.strip_prefix("define ").filter(|_| a.mode == Mode::Home) {
            a.recall(w.trim());
        }
    }

    fn forget(&self, a: &mut App) {
        a.features.dictionary.words = Vec::new();
    }

    fn fetch(&self, a: &mut App, text: String) {
        a.look_up(text);
    }

    fn ask(&self, _: Mode, text: &str, d: &mut Details) {
        panel::ask(text, d);
    }
}
