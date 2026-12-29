//! The pages of the desktop's own settings.

pub mod acts;
pub mod help;
pub mod list;
pub mod panel;
mod state;
pub use state::State;

use crate::features::Feature;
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
    mode: Mode::System,
    name: "System Settings",
    words: "system preferences control panel configure options kcm",
    glyph: Glyph::Sliders,
    color: Color::rgb(0x94a3b8),
    key: 'y',
    hint: "Search the settings of the desktop",
    what: "Every page of the desktop's own settings",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "system.words" "Keywords" "Typed before a space on the first page" Text("y, settings"), "y, settings, preferences";
    "system.home" "In every search" "Pages of the settings among the results of the first page" Switch, "yes";
};

pub struct System;
impl Feature for System {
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
        list::system(a, q)
    }

    fn answer(&self, a: &App, text: &str, out: &mut Vec<Row>) {
        list::answer(a, text, out);
    }

    fn bytes(&self, a: &App) -> usize {
        a.features.system.panels.heap() * 2
    }

    fn typed(&self, a: &mut App, text: &str) {
        if a.mode == Mode::Home && list::ENDS.iter().any(|p| text.to_lowercase().starts_with(p)) {
            a.read_processes();
        }
    }

    fn forget(&self, a: &mut App) {
        a.features.system.processes = Vec::new();
    }

    fn shown(&self, a: &mut App) {
        a.load_panels();
    }
}
