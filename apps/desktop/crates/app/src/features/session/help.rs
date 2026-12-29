//! Its page in the help, and what is shown of it moving.

use crate::help::{HERE, Page};
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::Rows;

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Lock, sleep, log out, restart and shut down. All that could lose your work ask first. Only what this computer can do is listed."],
    tries: &[("restart", "Also from the first page")],
    keys: &[("Enter", "Do it, after a question where one is needed")],
    filters: "",
    network: HERE,
    more: &[
        ("More", &[("lock", "At once"), ("sleep", "Until you are back, where the computer can"), ("shut down", "Asks first")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("restart", Rows(&[("Restart", "Asks first")], 0), "Enter", "Asks, then does it"),
    scene("lock", Rows(&[("Lock", "At once")], 0), "Enter", "Locks the screen"),
];
