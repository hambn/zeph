//! Files and folders: recent ones, search and walking through them.

pub mod acts;
mod eyes;
pub mod filters;
pub mod help;
mod index;
pub mod list;
pub mod panel;
mod refresh;
mod search;
mod state;
pub use state::State;

use crate::control::{ControlApp, Group};
use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Mode};
use crate::launcher::App;
use crate::launcher::filters::Filter;
use crate::launcher::rows::List;
use crate::load::Heap;
use crate::prefs::{self, Pref, prefs};
use crate::prefs::Kind::*;
use crate::tools::Tool;
use crate::ui::glyphs::Glyph;
use engine::files;
use paint::canvas::Color;

pub const ABOUT: About = About {
    mode: Mode::Files,
    name: "Files",
    words: "folders documents browse recent",
    glyph: Glyph::Folder,
    color: Color::rgb(0x4fc1e9),
    key: 'f',
    hint: "Find a file or folder",
    what: "Recent files, search and folders",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "files.words" "Keywords" "Typed before a space on the first page" Text("f, file, files"), "f, file, files, find";
    "files.skip" "Folders to leave out" "By name or by path, with commas between them" Text("Archive, ~/Work/old"), "";
    "files.refresh" "Look for new files" "So that they are found at once, also while Zeph is closed. Never on battery then, and only when nothing else needs the computer" Choice(&["Every 10 minutes", "Every hour", "Every day", "Only while in use"]), "Every 10 minutes";
    "files.details" "Search details" "Who made it, its title, when a photo was taken and with what: read from music, pictures, videos and documents beforehand, and kept on this computer" Switch, "yes";
    "files.inside" "Search inside files" "After names, look for the words in texts and documents. Files are read only while you search, and nothing is sent anywhere" Choice(&["Everywhere", "Only in Files", "Never"]), "Everywhere";
    "files.pictures" "Search text in pictures" "Also in films and in scanned documents. A model reads them once, beforehand: slowly, never on battery, and only when nothing else needs the computer. Nothing is sent anywhere" Switch, "no";
    "files.models" "Models that read pictures" "Those that are used, of the ones that were downloaded" Text("quick"), "quick";
    "files.home" "In every search" "Files among the results of the first page" Switch, "yes";
};

pub struct Files;
impl Tool for Files {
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
        list::tabs()
    }

    fn rows(&self, a: &App, q: &str) -> List {
        list::files(a, q)
    }

    fn bytes(&self, a: &App) -> usize {
        a.tools.files.recent.heap() + a.tools.files.found.heap() + a.tools.files.inside.heap()
    }

    fn settle(&self, a: &mut App) {
        files::keep_details(prefs::on(&a.world.set, "files.details"));
        if files::leave_out(&prefs::list(&a.world.set, "files.skip")) && a.world.opened > 0 {
            a.index();
        }
        if eyes::follow(&a.world.set) && a.world.opened > 0 {
            a.follow(refresh::every(a));
        }
        // Words that were taken out of documents are of no use then.
        if prefs::get(&a.world.set, "files.inside") == "Never" {
            files::forget();
        }
    }

    fn filtered(&self) -> bool {
        true
    }

    fn offers(&self, a: &App) -> Vec<Filter> {
        filters::offers(a)
    }

    fn sure(&self, w: &str) -> Option<Filter> {
        filters::sure(w)
    }

    fn maybe(&self, a: &App, q: &str) -> Option<Filter> {
        filters::maybe(a, q)
    }

    fn tabs_by_name(&self) -> bool {
        true
    }

    fn settings(&self, s: &ControlApp) -> Vec<Group> {
        s.readers()
    }

    fn shown(&self, a: &mut App) {
        refresh::refresh(a);
    }
}
