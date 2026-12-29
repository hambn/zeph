//! Searching the web, in the browser or right here.

pub mod filters;
pub mod help;
pub mod list;
pub mod panel;
mod state;
pub use state::State;

use crate::features::Feature;
use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Mode, What};
use crate::launcher::App;
use crate::launcher::filters::Filter;
use crate::launcher::rows::List;
use crate::load::Heap;
use crate::prefs::{Pref, prefs};
use crate::prefs::Kind::*;
use crate::ui::glyphs::Glyph;
use paint::canvas::Color;

pub const ABOUT: About = About {
    mode: Mode::Web,
    name: "Web search",
    words: "internet browser online",
    glyph: Glyph::Globe,
    color: Color::rgb(0x60a5fa),
    key: 's',
    hint: "Search the web",
    what: "In your browser, or right here",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "web.words" "Keywords" "Typed before a space on the first page" Text("s, web, search"), "s, web, search";
    "web.engine" "Search site" "Used first; the others stay in the list" Choice(&["Most used", "Google", "DuckDuckGo", "Brave", "Startpage", "Bing"]), "Most used";
    "web.results" "Results here" "Where Tab gets them from. Nothing is sent before you press it" Choice(&["DuckDuckGo", "Wikipedia", "SearXNG", "Off"]), "DuckDuckGo";
    "web.server" "SearXNG address" "Of a server that allows the JSON format" Text("https://…"), "";
    "web.preview" "Preview pages" "Reads the text and one picture of the selected result, without running anything" Switch, "yes";
    "web.off" "Sites" "Turn off the ones you never search" Many(engines), "";
};

fn engines() -> Vec<String> {
    engine::web::ENGINES.iter().map(|e| e.name.to_string()).collect()
}

pub struct Web;
impl Feature for Web {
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
        list::websites(a, q)
    }

    fn bytes(&self, a: &App) -> usize {
        let web = &a.features.web;
        web.results.as_ref().map_or(0, |r| r.2.heap()) + web.pages.iter().map(|p| size_of_val(p) + p.0.heap() + p.1.as_ref().map_or(0, Heap::heap)).sum::<usize>()
    }

    fn selected(&self, a: &mut App, what: &What) {
        match what {
            What::Found(f) => a.read_page(&f.url),
            _ => a.leave_page(),
        }
    }

    fn tab(&self, a: &mut App, what: &What) -> bool {
        let here = if let What::Web { engine, q } = what { panel::here(a, *engine, q) } else { None };
        here.map(|t| a.fetch(Mode::Web, t)).is_some()
    }

    fn forget(&self, a: &mut App) {
        a.features.web = State::default();
    }

    fn fetch(&self, a: &mut App, text: String) {
        a.search_web(text);
    }

    fn filtered(&self) -> bool {
        true
    }

    fn offers(&self, _: &App) -> Vec<Filter> {
        filters::offers()
    }

    fn sure(&self, w: &str) -> Option<Filter> {
        filters::sure(w)
    }

    fn maybe(&self, _: &App, q: &str) -> Option<Filter> {
        filters::maybe(q)
    }
}
