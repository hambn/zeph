//! Its page in the help, and what is shown of it moving.

use crate::help::{HERE, Page};
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::Rows;

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Keeps what you copy: texts, links, pictures, colours and files. Choosing one copies it again.", "Passwords that a password manager marks as secret are never kept. What is pinned stays at the top and is never forgotten."],
    tries: &[("https", "Links with this in them"), ("image", "Pictures")],
    keys: &[("Enter", "Copy it again"), ("Ctrl+Shift+P", "Pin or unpin"), ("Ctrl+Delete", "Forget it"), ("Ctrl+Shift+Delete", "Forget all but the pinned"), ("Tab", "The next kind")],
    filters: "A time: today, week, month or year, then Tab.",
    network: HERE,
    more: &[
        ("More", &[("#", "Colours and headings"), ("today", "Then Tab: copied today"), ("@", "Addresses")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("", Rows(&[("https://example.org", "Link, just now"), ("Meet at the station at six", "Text, 5 minutes ago"), ("Screenshot", "Picture, today")], 1), "Enter", "Copies it again"),
    scene("station", Rows(&[("Meet at the station at six", "Text, 5 minutes ago")], 0), "Ctrl+Shift+P", "Pins it, so it stays"),
];
