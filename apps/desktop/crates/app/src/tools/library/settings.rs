//! Its page in the settings window: what is kept, and a way to add to it.

use crate::control::{Control, ControlApp, Do, Group, Row};
use crate::run;
use crate::ui::glyphs::Glyph;
use engine::library;

impl ControlApp {
    pub(crate) fn shelf(&self) -> Vec<Group> {
        let mut rows: Vec<Row> = self.library.iter().map(|k| {
            let g = if k.link() { Glyph::Link } else { Glyph::Text };
            let ask = format!("Drop “{}” from your library?", k.word);
            let mut line: String = k.text.lines().next().unwrap_or("").chars().take(70).collect();
            if line.len() < k.text.len() {
                line.push('…');
            }
            Row::line(g, &k.word, line).small(Glyph::Trash, Do::Ask(ask, "Drop", Box::new(Do::Unshelve(k.word.clone()))))
        }).collect();
        if rows.is_empty() {
            rows.push(Row::line(Glyph::Star, "Nothing kept yet", "Type its word on the first page, and a link opens or a text is copied"));
        }
        vec![
            Group { title: "Kept".into(), rows },
            Group {
                title: "Add".into(),
                rows: vec![
                    Row::new("Word", "What you will type", Control::Text("add.word".into(), "mail")),
                    Row::new("Link or text", "%s in a link takes the words after it; {date}, {time} and {clipboard} are filled in", Control::Text("add.text".into(), "me@example.org")).button("Keep", Do::Shelve),
                ],
            },
        ]
    }

    pub(crate) fn shelve(&mut self) {
        let of = |s: &ControlApp, k: &str| s.drafts.get(k).cloned().unwrap_or_default();
        let (word, text) = (of(self, "add.word"), of(self, "add.text"));
        if word.trim().is_empty() || text.trim().is_empty() {
            return self.edit(if word.trim().is_empty() { "add.word" } else { "add.text" });
        }
        match library::set(&word, Some(&text)) {
            Ok(()) => {
                self.drafts.remove("add.word");
                self.drafts.remove("add.text");
                self.tell(format!("Kept as “{}”", library::word(&word)));
            }
            Err(e) => self.tell(format!("It could not be kept: {e}")),
        }
        self.look_up();
        run::tell("reload");
    }

    pub(crate) fn unshelve(&mut self, word: String) {
        if let Err(e) = library::set(&word, None) {
            self.tell(format!("It could not be dropped: {e}"));
        }
        self.look_up();
        run::tell("reload");
    }
}
