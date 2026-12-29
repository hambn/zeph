//! Its page in the help, and what is shown of it moving.

use crate::help::{HERE, Page};
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::Rows;

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Every page of the desktop's own settings: those of System Settings and Info Center on Plasma, those of Settings on GNOME and on Windows. Names, descriptions and other words for them come from the desktop itself, so what is installed later is here too.", "The first page finds them as well, under a heading of their own."],
    tries: &[("dark mode", "What the desktop says is about that"), ("shortcuts", "A page by its name")],
    keys: &[("Enter", "Open it")],
    filters: "",
    network: HERE,
    more: &[
        ("More", &[("wifi", "Networks"), ("sound", "Speakers and microphones"), ("night light", "By what it does"), ("printer", "Devices")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("dark mode", Rows(&[("Colours", "System Settings"), ("Night Light", "System Settings")], 0), "Enter", "Opens the page"),
    scene("shortcuts", Rows(&[("Shortcuts", "System Settings")], 0), "Enter", "Opens the page"),
];
