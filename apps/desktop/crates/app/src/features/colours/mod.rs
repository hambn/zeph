//! A colour in every way of writing it, its shades and its contrast.

pub mod acts;
pub mod help;
pub mod list;
pub mod panel;
mod state;
pub use state::State;

use crate::features::{self, Feature};
use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Mode, Row};
use crate::launcher::App;
use crate::launcher::rows::List;
use crate::load::Heap;
use crate::prefs::{Pref, prefs};
use crate::prefs::Kind::*;
use crate::ui::glyphs::Glyph;
use paint::canvas::Color;

pub const ABOUT: About = About {
    mode: Mode::Colors,
    name: "Colours",
    words: "colors picker contrast palette hex",
    glyph: Glyph::Palette,
    color: Color::rgb(0xff6bd6),
    key: 'o',
    hint: "A colour, such as #ff6363 or teal",
    what: "Pick, compare and convert colours",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "colours.words" "Keywords" "Typed before a space on the first page" Text("o, colour, color"), "o, colour, color, colours, colors";
};

pub struct Colours;
impl Feature for Colours {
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
        list::colors(a, q)
    }

    fn answer(&self, a: &App, text: &str, out: &mut Vec<Row>) {
        list::answer(a, text, out);
    }

    fn read(&self, s: &mut features::State, line: &[&str]) {
        if let ["color", v] = line {
            s.colours.colors.extend(u32::from_str_radix(v, 16).ok());
        }
    }

    fn write(&self, s: &features::State, out: &mut String) {
        s.colours.colors.iter().for_each(|c| *out += &format!("color\t{c:06x}\n"));
    }

    fn bytes(&self, a: &App) -> usize {
        a.features.colours.colors.heap()
    }

    fn empty(&self, _: &App, typed: bool) -> Option<&'static str> {
        typed.then_some("Not a colour yet. Try #ff6363, teal or rgb(20, 40, 90)")
    }
}
