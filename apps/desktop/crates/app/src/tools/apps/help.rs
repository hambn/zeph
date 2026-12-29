//! Its page in the help, and what is shown of it moving.

use crate::help::{HERE, Page};
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::Rows;

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Everything that is installed, sorted by name and grouped by category. What you open often moves up in every search.", "Actions of applications, such as a new private window, are found by their own names too."],
    tries: &[("fire", "The start of a name"), ("vsc", "First letters: Visual Studio Code"), ("browser", "What it is")],
    keys: &[("Enter", "Open it"), ("Ctrl+Enter", "Go to its window, if one is open"), ("Tab", "The next category")],
    filters: "The categories above the list. Typing the name of one and pressing Tab chooses it.",
    network: HERE,
    more: &[
        ("More", &[("office", "All of a kind"), ("private window", "What an application can do"), ("term", "The usual word for it")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("fire", Rows(&[("Firefox", "Web browser"), ("Firewall", "System")], 0), "Enter", "Opens it"),
    scene("vsc", Rows(&[("Visual Studio Code", "By its first letters")], 0), "Ctrl+Enter", "Goes to its open window"),
    scene("browser", Rows(&[("Firefox", "Web browser"), ("Chromium", "Web browser"), ("Helium", "Web browser")], 1), "Down", "Chooses the next one"),
];
