//! Its page in the help, and what is shown of it moving.

use crate::help::{HERE, Page};
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::Rows;

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Every emoji, by name and by what people call it. The ones you use come first."],
    tries: &[("party", "By occasion"), ("thumbs", "By name"), ("flag jp", "Flags, by country")],
    keys: &[("Enter", "Copy it"), ("Ctrl+Enter", "The next skin tone"), ("Ctrl+Shift+Enter", "Copy it and stay, to take several"), ("Tab", "The next group")],
    filters: "",
    network: HERE,
    more: &[
        ("More", &[("heart", "Every colour of it"), ("cat", "Animals"), ("arrow", "Signs"), ("clock", "Hours")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("party", Rows(&[("🎉  Party popper", "Celebration"), ("🥳  Partying face", "Celebration"), ("🎈  Balloon", "Celebration")], 0), "Enter", "Copies it"),
    scene("flag jp", Rows(&[("🇯🇵  Flag: Japan", "Flags")], 0), "Ctrl+Shift+Enter", "Copies it and stays"),
];
