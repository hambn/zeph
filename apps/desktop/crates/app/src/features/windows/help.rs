//! Its page in the help, and what is shown of it moving.

use crate::help::{HERE, Page};
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::Tiles;

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Every open window, with a picture of it where the desktop allows that. Go to one, close it, or make it smaller."],
    tries: &[],
    keys: &[("Enter", "Go to the window"), ("Ctrl+Enter", "Minimise it"), ("Ctrl+Delete", "Close it")],
    filters: "One application: type its name, then Tab.",
    network: HERE,
    more: &[
        ("Find one", &[("firefox", "All windows of an application"), ("invoice", "By what its title says")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("", Tiles(&["Browser", "Editor", "Terminal"], 1), "Enter", "Goes to the window"),
    scene("term", Tiles(&["Terminal"], 0), "Ctrl+Delete", "Closes it"),
];
