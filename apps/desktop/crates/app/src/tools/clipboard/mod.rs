//! What was copied, to copy again.

pub mod acts;
pub mod help;
pub mod list;
pub mod panel;
mod state;
pub use state::State;

use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Mode};
use crate::launcher::App;
use crate::launcher::filters::{self, Filter};
use crate::launcher::rows::List;
use crate::load::Heap;
use crate::prefs::{self, Pref, prefs};
use crate::prefs::Kind::*;
use crate::tools::Tool;
use crate::ui::glyphs::Glyph;
use paint::canvas::Color;

pub const ABOUT: About = About {
    mode: Mode::Clipboard,
    name: "Clipboard",
    words: "history copied paste",
    glyph: Glyph::Clipboard,
    color: Color::rgb(0xf5a623),
    key: 'b',
    hint: "Search what you copied",
    what: "What you copied, to copy again",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "clipboard.words" "Keywords" "Typed before a space on the first page" Text("b, clip, clipboard"), "b, clip, clipboard, paste";
    "clipboard.keep" "Keep" "The oldest go first; what is pinned stays" Choice(&["50", "200", "500", "1000"]), "500";
    "clipboard.images" "Pictures" "Keep copied pictures as well" Switch, "yes";
    "clipboard.ocr" "Search text with OCR" "Read text in copied pictures and files so you can search them here" Switch, "yes";
    "clipboard.models" "OCR models for Clipboard" "Downloaded OCR models used by Clipboard" Text(""), "";
};

pub struct Clipboard;
impl Tool for Clipboard {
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

    fn tabs(&self, _: &App) -> Vec<String> {
        list::CLIP_TABS.iter().map(|t| t.to_string()).collect()
    }

    fn rows(&self, a: &App, q: &str) -> List {
        list::clips(a, q)
    }

    fn opens(&self) -> Option<char> {
        Some(';')
    }

    fn bytes(&self, a: &App) -> usize {
        a.tools.clipboard.clips.list.heap()
    }

    fn settle(&self, a: &mut App) {
        a.tools.clipboard.pictures = prefs::on(&a.world.set, "clipboard.images");
        a.tools.clipboard.ocr = crate::models::ocr_enabled(&a.world.set) && prefs::on(&a.world.set, "clipboard.ocr");
        a.tools.clipboard.clips.keep = prefs::get(&a.world.set, "clipboard.keep").parse().unwrap_or(500);
    }

    fn enter(&self, a: &mut App) {
        acts::backfill_ocr(a);
    }

    fn filtered(&self) -> bool {
        true
    }

    fn offers(&self, _: &App) -> Vec<Filter> {
        filters::times().collect()
    }

    fn maybe(&self, _: &App, q: &str) -> Option<Filter> {
        filters::time(q)
    }

    fn tabs_by_name(&self) -> bool {
        true
    }

    fn empty(&self, a: &App, typed: bool) -> Option<&'static str> {
        (!typed && a.tab == 0).then_some("What you copy from now on is kept here")
    }
}
