//! What is kept on this computer.

use crate::control::ControlApp;
use crate::control::parts::{Do, Group, Row};
use crate::ui::glyphs::Glyph;
use engine::{dirs, files};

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
        let file = engine::settings::file();
        vec![
            Group { title: String::new(), rows: vec![copies, habits, cache] },
            Group { title: String::new(), rows: vec![Row::line(Glyph::Text, "Settings file", format!("{}, for those who like to edit by hand", dirs::short(&file.to_string_lossy()))).button("Open", Do::Open(file.to_string_lossy().into_owned()))] },
        ]
    }
}
