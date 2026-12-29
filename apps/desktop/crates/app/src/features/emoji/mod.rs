//! Every emoji, to find and copy.

pub mod acts;
pub mod help;
pub mod list;
pub mod panel;
mod state;
pub use state::State;

use crate::features::{self, Feature};
use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Mode};
use crate::launcher::App;
use crate::launcher::rows::List;
use crate::launcher::view::Cell;
use crate::prefs::{Pref, prefs};
use crate::prefs::Kind::*;
use crate::ui::glyphs::Glyph;
use paint::canvas::Color;

pub const ABOUT: About = About {
    mode: Mode::Emoji,
    name: "Emoji",
    words: "smileys symbols emoticons",
    glyph: Glyph::Smile,
    color: Color::rgb(0xffcc4d),
    key: 'e',
    hint: "Search emoji",
    what: "Find and copy an emoji",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "emoji.words" "Keywords" "Typed before a space on the first page" Text("e, emoji"), "e, emoji, smiley";
};

pub struct Emoji;
impl Feature for Emoji {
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

    fn tabs(&self, a: &App) -> Vec<String> {
        list::tabs(a)
    }

    fn rows(&self, a: &App, q: &str) -> List {
        list::emojis(a, q)
    }

    fn opens(&self) -> Option<char> {
        Some(':')
    }

    fn read(&self, s: &mut features::State, line: &[&str]) {
        if let ["tone", v] = line {
            s.emoji.tone = v.parse().unwrap_or(0).min(5);
        }
    }

    fn write(&self, s: &features::State, out: &mut String) {
        *out += &format!("tone\t{}\n", s.emoji.tone);
    }

    fn grid(&self) -> Option<(usize, f32, Cell)> {
        Some((7, 56.0, Cell::Emoji))
    }

    fn tab_sign(&self, i: usize) -> Option<Glyph> {
        // For the groups, in their order; the first tab is not one.
        const GROUPS: [Glyph; 9] = [Glyph::Smile, Glyph::User, Glyph::Leaf, Glyph::Cup, Glyph::Car, Glyph::Ball, Glyph::Bulb, Glyph::Heart, Glyph::Flag];
        GROUPS.get(i.checked_sub(1)?).copied()
    }
}
