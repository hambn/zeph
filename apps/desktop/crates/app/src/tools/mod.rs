//! One folder for each tool. The list below is where they are named; the
//! rest of Zeph asks a tool for what it needs through [`Tool`]: its
//! list and filters, what it keeps, and what it does at the moments that
//! concern it. In a folder, `mod.rs` says what the tool is, and as far as it
//! needs them `list.rs` makes its rows, `panel.rs` what stands beside one,
//! `acts.rs` does what is asked, and `state.rs` holds what it remembers.
//! What the user adds is not here but in `extensions`.

pub mod apps;
pub mod clipboard;
pub mod colours;
pub mod convert;
pub mod dictionary;
pub mod emoji;
pub mod files;
pub mod library;
pub mod maths;
pub mod ocr;
pub mod playing;
pub mod session;
pub mod stt;
pub mod system;
pub mod translate;
pub mod web;
pub mod windows;

use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Details, Mode, Row, What};
use crate::launcher::filters::Filter;
use crate::launcher::rows::List;
use crate::prefs::Pref;
use crate::ui::glyphs::Glyph;
use crate::control::{Group, ControlApp};
use crate::launcher::{App, Hit};
use crate::launcher::view::Cell;
use engine::dirs;
use engine::maths::Answer;
use host::{Host, Key, Mods};
use paint::canvas::Canvas;

/// What a tool is, and what it does where that differs from the others.
pub trait Tool: Sync {
    /// Its name, key, sign and words.
    fn about(&self) -> &'static About;
    /// Its settings, in the order they are shown.
    fn prefs(&self) -> &'static [Pref];
    /// Its page in the help.
    fn page(&self) -> &'static Page;
    /// The chips above its list.
    fn tabs(&self, _: &App) -> Vec<String> {
        Vec::new()
    }

    /// Its list, for what is typed.
    fn rows(&self, a: &App, q: &str) -> List;
    /// What it answers on the first page as something is typed, put among what
    /// the tools before it answered.
    fn answer(&self, _: &App, _: &str, _: &mut Vec<Row>) {}
    /// What that page shows moving.
    fn scenes(&self) -> &'static [Scene] {
        &[]
    }

    /// A character that opens it, typed first on the first page.
    fn opens(&self) -> Option<char> {
        None
    }

    /// Whether it makes sense to come back to it as it was left. Not where
    /// everything has changed by then, or a second Enter could do harm.
    fn resumes(&self) -> bool {
        true
    }

    // ---- narrowing its list ----------------------------------------------

    /// Whether the button beside the field has filters to offer.
    fn filtered(&self) -> bool {
        false
    }

    /// The filters that button offers.
    fn offers(&self, _: &App) -> Vec<Filter> {
        Vec::new()
    }

    /// A word that can mean nothing else, taken as soon as a space follows.
    fn sure(&self, _: &str) -> Option<Filter> {
        None
    }

    /// What a word could mean, to be taken with Tab. It comes folded.
    fn maybe(&self, _: &App, _: &str) -> Option<Filter> {
        None
    }

    /// Whether typing the name of one of its tabs offers that tab.
    fn tabs_by_name(&self) -> bool {
        false
    }

    // ---- how it looks ----------------------------------------------------

    /// What its empty list says, where the usual words will not do. `typed`
    /// is whether there is text in the field.
    fn empty(&self, _: &App, _: bool) -> Option<&'static str> {
        None
    }

    /// Rows that stand side by side: how many, how tall and how drawn.
    fn grid(&self) -> Option<(usize, f32, Cell)> {
        None
    }

    /// Draw all there is below the tabs, in place of a list. Says whether it did.
    fn draw(&self, _: &mut App, _: &mut Canvas) -> bool {
        false
    }

    /// A sign shown on a tab in place of its name.
    fn tab_sign(&self, _: usize) -> Option<Glyph> {
        None
    }

    /// Beside a row that asks the internet for something.
    fn ask(&self, _: Mode, _: &str, _: &mut Details) {}
    /// Beside a row that leads here with a text: what it would show.
    fn preview(&self, _: &mut App, _: Mode, _: &str, _: &mut Details) -> Option<Answer> {
        None
    }

    /// Groups of its own on its page in the settings.
    fn settings(&self, _: &ControlApp) -> Vec<Group> {
        Vec::new()
    }

    // ---- what it remembers -----------------------------------------------

    /// Take back one line of what was written to disk, cut at its tabs.
    fn read(&self, _: &mut State, _: &[&str]) {}
    /// Add its lines to what is written to disk.
    fn write(&self, _: &State, _: &mut String) {}
    /// About how much memory what it holds takes.
    fn bytes(&self, _: &App) -> usize {
        0
    }

    // ---- keys and the pointer: each says whether that was for it ---------

    /// A letter pressed with Ctrl, in any mode.
    fn chord(&self, _: &mut App, _: char, _: Mods) -> bool {
        false
    }

    /// A key in its own mode, before it moves through the list.
    fn key(&self, _: &mut App, _: Key, _: char, _: Mods, _: &mut dyn Host) -> bool {
        false
    }

    /// Tab on a row that is its own.
    fn tab(&self, _: &mut App, _: &What) -> bool {
        false
    }

    /// The wheel at a place, by so much; `smooth` from a touchpad.
    fn wheel(&self, _: &mut App, _: (f32, f32), _: f32, _: bool) -> bool {
        false
    }

    /// Something it drew is held, and the pointer went from one place to another.
    fn dragged(&self, _: &mut App, _: &Hit, _: (f32, f32), _: (f32, f32)) {}

    // ---- moments, whether or not it is turned on --------------------------

    /// The settings were read.
    fn settle(&self, _: &mut App) {}
    /// Its mode is entered.
    fn enter(&self, _: &mut App) {}
    /// The text or the mode changed, and the list is made next.
    fn typed(&self, _: &mut App, _: &str) {}
    /// What is in the field was changed by hand.
    fn changed(&self, _: &mut App) {}
    /// Another row was selected.
    fn selected(&self, _: &mut App, _: &What) {}
    /// The launcher came up: look again at what may have changed meanwhile.
    fn shown(&self, _: &mut App) {}
    /// How often what it shows changes by itself, in milliseconds.
    fn beat(&self) -> Option<u32> {
        None
    }

    /// The launcher closed: what is quick to get again goes.
    fn forget(&self, _: &mut App) {}
    /// A key or a click asks it to get something from the internet.
    fn fetch(&self, _: &mut App, _: String) {}
}

macro_rules! tools {
    ($($folder:ident $name:ident),*) => {
        /// Every tool, in the order of the menu.
        pub const ALL: &[&dyn Tool] = &[$(&$folder::$name),*];
        /// What each of them is, in the same order.
        pub const MODES: &[About] = &[$($folder::ABOUT),*];
    };
}

#[rustfmt::skip]
tools!(apps Apps, files Files, clipboard Clipboard, ocr Ocr, stt Stt, windows Windows, emoji Emoji, translate Translate, dictionary Dictionary, maths Maths, colours Colours, convert Convert, web Web, playing Playing, library Library, system System, session Session);

/// What the tools remember while the launcher waits. Those that remember
/// nothing are not here.
#[derive(Default)]
pub struct State {
    pub files: files::State,
    pub clipboard: clipboard::State,
    pub ocr: ocr::State,
    pub stt: stt::State,
    pub windows: windows::State,
    pub emoji: emoji::State,
    pub translate: translate::State,
    pub dictionary: dictionary::State,
    pub maths: maths::State,
    pub colours: colours::State,
    pub convert: convert::State,
    pub web: web::State,
    pub playing: playing::State,
    pub library: library::State,
    pub system: system::State,
    pub session: session::State,
}

/// Where the little that is kept between days is written.
fn file() -> std::path::PathBuf {
    dirs::state().join("tools")
}

impl State {
    pub fn load() -> State {
        let mut s = State { files: files::State::load(), clipboard: clipboard::State::load(), convert: convert::State::load(), ..State::default() };
        for l in std::fs::read_to_string(file()).unwrap_or_default().lines() {
            let p: Vec<&str> = l.splitn(3, '\t').collect();
            ALL.iter().for_each(|f| f.read(&mut s, &p));
        }
        s
    }

    pub fn save(&self) {
        let mut s = String::new();
        ALL.iter().for_each(|f| f.write(self, &mut s));
        let _ = dirs::write(&file(), s.as_bytes());
    }
}

/// The tool behind a mode. A graph is Maths drawn; the first page and the
/// help belong to none.
pub fn of(mode: Mode) -> Option<&'static dyn Tool> {
    let mode = if mode == Mode::Graph { Mode::Maths } else { mode };
    ALL.iter().copied().find(|f| f.about().mode == mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_written_is_read_back() {
        let written = ["tone\t3", "ans\t42", "sum\t6*7\t42", "sum\t1+1\t2", "color\t3f7cf4", "color\t008080"];
        let mut s = State::default();
        for l in written {
            let p: Vec<&str> = l.splitn(3, '\t').collect();
            ALL.iter().for_each(|f| f.read(&mut s, &p));
        }
        let mut out = String::new();
        ALL.iter().for_each(|f| f.write(&s, &mut out));
        assert_eq!(out.lines().collect::<Vec<_>>(), written);
    }
}
