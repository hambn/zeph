//! Units, money, clocks and days.

pub mod card;
pub mod help;
pub mod list;
pub mod panel;
mod state;
pub use state::{State, money};

use crate::features::Feature;
use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Details, Mode, Row};
use crate::launcher::{App, Hit};
use crate::launcher::rows::List;
use crate::load::Heap;
use crate::prefs::{Pref, prefs};
use crate::prefs::Kind::*;
use crate::ui::glyphs::Glyph;
use engine::maths::Answer;
use paint::canvas::Color;

pub const ABOUT: About = About {
    mode: Mode::Convert,
    name: "Convert",
    words: "units currency time zone length weight temperature",
    glyph: Glyph::Ruler,
    color: Color::rgb(0x2dd4bf),
    key: 'u',
    hint: "12 kg to lb, 50 usd in eur, time in tokyo",
    what: "Units, currency and time zones",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "convert.words" "Keywords" "Typed before a space on the first page" Text("u, convert"), "u, convert, units";
    "convert.money" "Your currency" "Amounts are turned into this when you name no other" Text("From the desktop’s region"), "";
};

pub struct Convert;
impl Feature for Convert {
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
        list::conversions(a, q)
    }

    fn answer(&self, a: &App, text: &str, out: &mut Vec<Row>) {
        list::answer(a, text, out);
    }

    fn bytes(&self, a: &App) -> usize {
        a.features.convert.rates.as_ref().map_or(0, |r| r.list.heap())
    }

    fn dragged(&self, a: &mut App, held: &Hit, _: (f32, f32), to: (f32, f32)) {
        if let Hit::Ruler(i) = held {
            card::drag(a, *i, to.0);
        }
    }

    fn changed(&self, a: &mut App) {
        a.features.convert.shift = 0;
    }

    fn fetch(&self, a: &mut App, _: String) {
        a.fetch_rates();
    }

    fn empty(&self, _: &App, typed: bool) -> Option<&'static str> {
        typed.then_some("Keep typing: there is no answer to this yet")
    }

    fn ask(&self, mode: Mode, text: &str, d: &mut Details) {
        panel::ask(mode, text, d);
    }

    fn preview(&self, _: &mut App, _: Mode, text: &str, _: &mut Details) -> Option<Answer> {
        engine::convert::answer(text)
    }
}
