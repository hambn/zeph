//! A text in another language.

pub mod acts;
pub mod card;
pub mod help;
pub mod list;
pub mod panel;
mod state;
pub use state::{State, Translated, source};

use crate::desk;
use crate::features::Feature;
use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Mode, Row};
use crate::launcher::App;
use crate::launcher::rows::{List, flat};
use crate::load::Heap;
use crate::prefs::{Pref, prefs};
use crate::prefs::Kind::*;
use crate::ui::glyphs::Glyph;
use host::Mods;
use paint::canvas::Color;

pub const ABOUT: About = About {
    mode: Mode::Translate,
    name: "Translate",
    words: "translation language",
    glyph: Glyph::Translate,
    color: Color::rgb(0x34c77b),
    key: 't',
    hint: "Text to translate",
    what: "Between languages; sent when you press Enter",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "translate.words" "Keywords" "Typed before a space on the first page" Text("t, translate"), "t, translate";
    "translate.service" "Service" "Who translates, and gets the text. LibreTranslate needs the address of a server, yours or one you trust" Choice(&["MyMemory", "LibreTranslate"]), "MyMemory";
    "translate.server" "LibreTranslate address" "Such as http://localhost:5000" Text("https://…"), "";
    "translate.off" "Languages" "Turn off the ones you never need" Many(languages), "";
};

fn languages() -> Vec<String> {
    engine::net::LANGUAGES.iter().map(|l| l.0.to_string()).collect()
}

pub struct Translate;
impl Feature for Translate {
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
        flat(list::languages(a, q))
    }

    fn answer(&self, a: &App, text: &str, out: &mut Vec<Row>) {
        list::answer(a, text, out);
    }

    fn bytes(&self, a: &App) -> usize {
        a.features.translate.translated.iter().map(|x| size_of_val(x) + x.text.heap() + x.result.text.heap()).sum()
    }

    fn enter(&self, a: &mut App) {
        a.features.translate.languages = list::by_use(a);
        a.features.translate.from = None;
        a.speaks = desk::system().speaks();
    }

    fn chord(&self, a: &mut App, letter: char, mods: Mods) -> bool {
        a.mode == Mode::Translate && letter == 'v' && !mods.shift && acts::paste(a)
    }

    fn wheel(&self, a: &mut App, at: (f32, f32), dy: f32, smooth: bool) -> bool {
        card::wheel(a, at.0, at.1, dy * if smooth { 1.0 } else { 4.0 })
    }

    fn changed(&self, a: &mut App) {
        a.features.translate.read = [0.0; 2];
    }

    fn forget(&self, a: &mut App) {
        a.features.translate.translated = Vec::new();
    }
}
