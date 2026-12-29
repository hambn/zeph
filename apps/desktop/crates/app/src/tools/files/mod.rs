//! Files and folders: recent ones, search and walking through them.

pub mod acts;
pub mod filters;
pub mod help;
mod index;
pub mod list;
pub mod panel;
mod refresh;
mod search;
mod state;
pub use state::State;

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
    "files.refresh" "Look for new files" "How often folders are looked through for changes, while in use. Drives that tell what changed (NTFS on Windows) don't wait for it" Choice(&["Every 10 minutes", "Every hour", "Every day"]), "Every 10 minutes";
    "files.inside" "Search inside files" "After names, look for the words in texts and documents. Files are read only while you search, and nothing is sent anywhere" Choice(&["Everywhere", "Only in Files", "Never"]), "Everywhere";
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
        if files::leave_out(&prefs::list(&a.world.set, "files.skip")) && a.world.opened > 0 {
            a.index();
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

    fn shown(&self, a: &mut App) {
        refresh::refresh(a);
    }
}
