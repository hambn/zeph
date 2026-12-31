//! Files and folders: recent ones, search and walking through them.

pub mod acts;
pub mod eyes;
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

fn ocr_kinds() -> Vec<String> {
    ["Pictures", "Videos", "PDFs", "Documents"].map(String::from).into()
}

pub const VIDEO_OCR_MODES: &[&str] = &["Adaptive", "Thorough (1 fps)", "Balanced (every 2s)", "Fast (every 5s)", "Off"];
pub const OCR_WHEN_MODES: &[&str] = &["Only in Files", "While Zeph is open", "Always in background"];

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "files.words" "Keywords" "Typed before a space on the first page" Text("f, file, files"), "f, file, files, find";
    "files.skip" "Folders to leave out" "By name or by path, with commas between them" Text("Archive, ~/Work/old"), "";
    "files.refresh" "Look for new files" "So that they are found at once, also while Zeph is closed. Never on battery then, and only when nothing else needs the computer" Choice(&["Every 10 minutes", "Every hour", "Every day", "Only while in use"]), "Only while in use";
    "files.details" "Search details" "Who made it, its title, when a photo was taken and with what: read from music, pictures, videos and documents beforehand, and kept on this computer" Switch, "yes";
    "files.inside" "Search inside files" "After names, look for the words in texts and documents. Files are read only while you search, and nothing is sent anywhere" Choice(&["Everywhere", "Only in Files", "Never"]), "Everywhere";
    "files.pictures" "Search text with OCR" "Read text in pictures, videos, scanned PDFs and office documents. Never runs on battery" Switch, "no";
    "files.ocr_when" "When to run OCR" "Only in Files stops OCR when you leave Files or close Zeph. While Zeph is open stops when closed" Choice(OCR_WHEN_MODES), "Only in Files";
    "files.ocr_kinds" "File types for OCR" "Which kinds of files OCR reads during indexing" Many(ocr_kinds), "";
    "files.video_ocr" "Video frame sampling" "How often video frames are read. Adaptive: 1 fps under 30 min, every 2s up to 1 hour, every 4s up to 2 hours, every 6s longer" Choice(VIDEO_OCR_MODES), "Adaptive";
    "files.models" "OCR models for Files" "Those that are used for file indexing, of the ones that were downloaded" Text("quick"), "quick";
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
        if files::leave_out(&prefs::list(&a.world.set, "files.skip")) && a.mode == Mode::Files {
            a.index();
        }
        let ocr_on = crate::models::ocr_enabled(&a.world.set) && prefs::on(&a.world.set, crate::models::ON);
        let ocr_when = prefs::get(&a.world.set, "files.ocr_when");
        if !crate::models::ocr_enabled(&a.world.set) {
            crate::run::worker::stop_index();
            crate::run::worker::stop_ocr();
            crate::models::hub().unload(ml::Kind::Ocr);
            eyes::follow(&a.world.set);
        } else if !ocr_on || (ocr_when == "Only in Files" && a.mode != Mode::Files) {
            crate::run::worker::stop_index();
        } else if eyes::follow(&a.world.set) && a.world.opened > 0 && (a.mode == Mode::Files || (ocr_when == "Always in background" && prefs::get(&a.world.set,"files.refresh")!="Only while in use" && prefs::memory_bytes(&a.world.set,"memory.idle").is_none())) {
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

    fn enter(&self, a: &mut App) {
        refresh::refresh_recent(a);
        refresh::refresh_index(a);
    }

    fn shown(&self, a: &mut App) {
        let need_recent = a.mode == Mode::Files
            || (a.world.has(Mode::Files)
                && (prefs::on(&a.world.set, "home.recent") && !prefs::off(&a.world.set, "home.kinds", "Files")
                    || prefs::on(&a.world.set, "home.ideas") && !prefs::off(&a.world.set, "home.from", "Downloads")));
        if need_recent {
            refresh::refresh_recent(a);
        }
    }

    fn forget(&self, a: &mut App) {
        a.tools.files.forget_lists();
    }
}
