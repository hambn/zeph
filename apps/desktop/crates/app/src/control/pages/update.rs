//! Its version, and the way to a newer one.

use crate::control::{ControlApp, News};
use crate::control::parts::{Below, Do, Group, Row};
use crate::ui::glyphs::Glyph;
use engine::dirs;

const NO_SOURCE: &str = if cfg!(windows) {
    "Open the installer of a newer Zeph, and it takes the place of this one. Your settings and history stay."
} else {
    "It was not built on this computer, or its source has moved. Open a newer Zeph file to update to it, or run “zeph setup” from the source folder to update from there."
};

impl ControlApp {
    pub(in crate::control) fn update(&self) -> Vec<Group> {
        let version = Row::line(Glyph::Star, format!("Zeph {}", env!("CARGO_PKG_VERSION")), "One program, with nothing in it from others");
        let Some(src) = &self.facts.source else {
            let r = Row::line(Glyph::Download, "Updates", NO_SOURCE);
            return vec![Group { title: String::new(), rows: vec![version, r] }];
        };
        let place = dirs::short(&src.to_string_lossy());
        let mut r = match &self.news {
            News::Unasked => Row::line(Glyph::Download, "Updates", "Asks the place the source came from. Nothing is asked before you press this.").button("Check", Do::Check),
            News::Busy(t) => Row::line(Glyph::Clock, *t, "You can go on with other things"),
            News::Same => Row::line(Glyph::Check, "Up to date", "There is nothing newer").button("Check", Do::Check),
            News::Newer(_, n) => Row::line(Glyph::Download, if *n == 1 { "One change is waiting".into() } else { format!("{n} changes are waiting") }, "Builds the new version and puts it in place of this one").button("Update", Do::Update),
            News::Failed(e) => {
                let mut r = Row::line(Glyph::Download, "That did not work", "").button("Try again", Do::Check);
                r.warn = e.clone();
                r
            }
            News::Done => Row::line(Glyph::Check, "Updated", "The new version is waiting in the background. Open this window again to see its settings."),
        };
        if let News::Newer(v, _) = &self.news {
            r.below = Below::Lines(v.clone());
        }
        let build = Row::line(Glyph::Folder, "Source", place).small(Glyph::Folder, Do::Open(src.to_string_lossy().into_owned()));
        let mut v = vec![Group { title: String::new(), rows: vec![version, r, build] }];
        v.push(Group {
            title: "What goes over the network".into(),
            rows: vec![Row::line(Glyph::Globe, "Only what you ask for", "Translations, words, web results, pages and covers are fetched when you use them, exchange rates once a day when you convert money. Each feature can be turned off, and nothing says who you are.")],
        });
        v
    }
}
