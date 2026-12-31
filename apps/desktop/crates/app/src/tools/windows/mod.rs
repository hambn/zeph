//! The open windows: go to one, make it smaller or close it.

pub mod acts;
pub mod help;
pub mod list;
pub mod panel;
mod state;
pub use state::State;

use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Mode, What};
use crate::launcher::App;
use crate::launcher::filters::Filter;
use crate::launcher::rows::{List, flat};
use crate::load::Heap;
use crate::prefs::{Pref, prefs};
use crate::prefs::Kind::*;
use crate::tools::Tool;
use crate::ui::glyphs::Glyph;
use engine::search::fold;
use paint::canvas::Color;

pub const ABOUT: About = About {
    mode: Mode::Windows,
    name: "Windows",
    words: "open switch tasks",
    glyph: Glyph::Window,
    color: Color::rgb(0x8b9cff),
    key: 'w',
    hint: "Search open windows",
    what: "Switch to, or close, open windows",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "windows.words" "Keywords" "Typed before a space on the first page" Text("w, window"), "w, window, switch";
    "windows.pictures" "Pictures of windows" "Where the desktop allows it" Switch, "yes";
    "windows.home" "In every search" "Open windows among the results of the first page" Switch, "yes";
};

pub struct Windows;
impl Tool for Windows {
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
        flat(list::windows(a, q).into_iter().map(|r| r.1).collect())
    }

    fn opens(&self) -> Option<char> {
        Some('>')
    }

    fn bytes(&self, a: &App) -> usize {
        a.tools.windows.open.capacity() * size_of::<host::Window>() + a.tools.windows.open.iter().map(|w| w.id.heap() + w.title.heap() + w.app.heap()).sum::<usize>()
    }

    fn selected(&self, a: &mut App, what: &What) {
        if let What::Window(w) = what {
            a.take_preview(&w.id);
        }
    }

    fn filtered(&self) -> bool {
        true
    }

    fn offers(&self, a: &App) -> Vec<Filter> {
        list::open_apps(a).into_iter().map(Filter::Of).collect()
    }

    fn maybe(&self, a: &App, q: &str) -> Option<Filter> {
        list::open_apps(a).into_iter().find(|n| fold(n).starts_with(q)).map(Filter::Of)
    }

    fn empty(&self, _: &App, typed: bool) -> Option<&'static str> {
        (!typed).then_some("No open windows")
    }

    fn forget(&self, a: &mut App) {
        a.tools.windows.open = Vec::new();
        a.tools.windows.taken.clear();
    }
}
