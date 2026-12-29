//! Everything that is installed.

pub mod acts;
pub mod help;
pub mod list;
pub mod panel;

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
    mode: Mode::Apps,
    name: "Apps",
    words: "applications programs software all",
    glyph: Glyph::Apps,
    color: Color::rgb(0x5b9dff),
    key: 'p',
    hint: "Filter apps",
    what: "Everything installed, by category",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "apps.words" "Keywords" "Typed before a space on the first page, with commas between them" Text("p, app, apps"), "p, app, apps, launch";
    "apps.actions" "Actions of applications" "Finds “New private window” and the like" Switch, "yes";
};

pub struct Apps;
impl Feature for Apps {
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
        list::tabs(a)
    }

    fn rows(&self, a: &App, q: &str) -> List {
        list::programs(a, q)
    }

    fn bytes(&self, a: &App) -> usize {
        // What is compared with is kept in small letters too.
        a.apps.heap() * 7 / 4
    }

    fn tabs_by_name(&self) -> bool {
        true
    }
}
