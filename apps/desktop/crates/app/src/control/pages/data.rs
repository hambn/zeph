//! What is kept on this computer.

use crate::control::ControlApp;
use crate::control::change::path_of;
use crate::control::parts::{Control, Do, Group, Row};
use crate::prefs;
use crate::ui::glyphs::Glyph;
use engine::{dirs, files, folders, settings};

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
        let mut v = vec![Group { title: String::new(), rows: vec![copies, habits, cache] }];
        v.push(Group { title: "The settings as files".into(), rows: vec![self.files()] });
        v.push(Group { title: "Folders".into(), rows: self.folders() });
        v
    }

    fn files(&self) -> Row {
        let names = match &self.set.files()[..] {
            [] => "Made as soon as you change something".to_string(),
            v => v.join(", "),
        };
        let mut open = Row::line(Glyph::Text, "Your settings", format!("{names}. What is changed in this window is written there, and every .json and .jsonc file you put there counts here")).button("Open", Do::Open(dirs::text(&settings::folder())));
        if let Some(w) = self.set.wrong() {
            open.warn = format!("There is a mistake in {w}. Until it is right nothing is changed");
        }
        open
    }

    /// Where each of the folders is, and the way to have it elsewhere.
    fn folders(&self) -> Vec<Row> {
        let settings = (folders::SETTINGS, "Settings", "All your settings, to keep with your dotfiles if you like");
        let rest = folders::ALL.iter().filter_map(|k| prefs::pref(k)).map(|p| (p.key, p.name, p.about));
        [settings].into_iter().chain(rest).map(|(key, name, about)| {
            let at = path_of(key);
            if key == folders::SETTINGS && settings::settled() {
                return Row::new(name, "The variable ZEPH_CONFIG says where it is", Control::Value(dirs::short(&dirs::text(&at))));
            }
            let row = Row::new(name, about, Control::Text(key.into(), "~/…"));
            if self.drafts.contains_key(key) {
                row.button("Move there", Do::Place(key, false))
            } else {
                row.small(Glyph::Folder, Do::Open(dirs::text(&at))).reset(at != folders::usual(key), Do::Place(key, true))
            }
        }).collect()
    }
}
