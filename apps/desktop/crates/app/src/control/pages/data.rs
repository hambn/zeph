//! What is kept on this computer.

use crate::control::{ControlApp, PLACE};
use crate::control::parts::{Control, Do, Group, Row};
use crate::prefs;
use crate::ui::glyphs::Glyph;
use engine::{dirs, files, settings};

impl ControlApp {
    pub(in crate::control) fn data(&self) -> Vec<Group> {
        let f = &self.facts;
        let ask = |q: &str, yes, d| Do::Ask(q.into(), yes, Box::new(d));
        let mut copies = Row::line(Glyph::Clipboard, "Clipboard history", if f.copies == 0 { "Empty".into() } else { format!("{} kept; what is pinned stays", f.copies) });
        if f.copies > 0 {
            copies = copies.button("Clear", ask("Forget everything you copied, except what is pinned?", "Clear", Do::ForgetCopies));
        }
        let mut habits = Row::line(Glyph::Star, "What it learned", "What you use and when, for the order of results and the suggestions. It never leaves this computer.");
        if f.habits {
            habits = habits.button("Forget", ask("Forget what you use most? Suggestions start from nothing again.", "Forget", Do::ForgetHabits));
        }
        let mut cache = Row::line(Glyph::Stack, "Kept for speed", format!("{} of file names, their details, covers and pages; it comes back by itself", files::size(f.cache)));
        if f.cache > 0 {
            cache = cache.button("Empty", Do::EmptyCache);
        }
        vec![Group { title: String::new(), rows: vec![copies, habits, cache] }, Group { title: "The settings as files".into(), rows: self.files() }]
    }

    /// Where the settings are kept, and in how many files.
    fn files(&self) -> Vec<Row> {
        let (dir, usual) = (settings::folder(), settings::usual());
        let names = match &self.set.files()[..] {
            [] => "Made as soon as you change something".to_string(),
            v => v.join(", "),
        };
        let mut open = Row::line(Glyph::Text, "Your settings", format!("{names}. What is changed in this window is written there, and what you write there counts here")).button("Open", Do::Open(dir.to_string_lossy().into_owned()));
        if let Some(w) = self.set.wrong() {
            open.warn = format!("There is a mistake in {w}. Until it is right nothing is changed");
        }
        let mut place = Row::new("Folder", "Everything moves along, extensions too. A folder that has settings in it already is taken as it is", Control::Text(PLACE.into(), "~/.config/zeph"));
        if settings::settled() {
            place = Row::new("Folder", "The variable ZEPH_CONFIG says where it is", Control::Value(dirs::short(&dir.to_string_lossy()).into()));
        } else if self.drafts.get(PLACE).is_some_and(|d| !d.is_empty()) {
            place = place.button("Move there", Do::Place(false));
        } else {
            place = place.reset(dir != usual, Do::Place(true));
        }
        let rest = [settings::FILES, settings::KIND].into_iter().filter_map(prefs::pref).map(|p| self.row_of(p));
        [open, place].into_iter().chain(rest).collect()
    }
}
