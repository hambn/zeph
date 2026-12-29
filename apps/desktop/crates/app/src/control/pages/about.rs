//! What Zeph is, where it comes from, and what it sends.

use crate::control::ControlApp;
use crate::control::parts::{Do, Group, Row};
use crate::ui::glyphs::Glyph;
use crate::update;

const HOME: &str = "https://github.com/hambn/zeph";

impl ControlApp {
    pub(in crate::control) fn about(&self) -> Vec<Group> {
        let page = |glyph, title: &str, note: &str, path: &str| Row::line(glyph, title, note).button("Open", Do::Open(format!("{HOME}{path}")));
        let kind = if update::is_nightly() { "A nightly version: newer than the stable one, and less tested" } else { "One program, with nothing in it from others" };
        vec![
            Group {
                title: String::new(),
                rows: vec![
                    Row::line(Glyph::Star, format!("Zeph {}", update::VERSION), kind),
                    page(Glyph::Globe, "Source code", "Open to everyone, on GitHub", ""),
                    page(Glyph::Text, "License", "MIT: use, change and share it freely", "/blob/main/LICENSE"),
                    page(Glyph::Help, "Report a problem", "Or ask for something that is missing. It takes a GitHub account", "/issues"),
                ],
            },
            Group {
                title: "What goes over the network".into(),
                rows: vec![Row::line(Glyph::Globe, "Only what you ask for", "Translations, words, web results, pages and covers are fetched when you use them, exchange rates once a day when you convert money, and newer versions as chosen under Updates. Each can be turned off, and nothing says who you are.")],
            },
        ]
    }
}
