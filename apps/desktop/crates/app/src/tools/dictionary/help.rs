//! Its page in the help, and what is shown of it moving.

use crate::help::Page;
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::{Card, Rows};

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["What a word means, how it sounds and is said, its forms, where it comes from, and words with the same or the opposite meaning.", "Words you looked up are kept, and open at once the next time, also without the internet. If there is no such word, it offers the ones spelled alike."],
    tries: &[("d monarch", "One letter and a space"), ("dictionary monarch", "The same, in full"), ("define serendipity", "Or as a question")],
    keys: &[("Enter", "Look it up, then copy the first meaning"), ("Ctrl+Enter", "Open it on Wiktionary"), ("PageDown", "Read on, as with the wheel")],
    filters: "",
    network: "The word goes to Wiktionary and to the Free Dictionary when you press Enter. Choose only one of them in the settings if you like.",
    more: &[
        ("More", &[("run", "One with very many meanings"), ("ephemeral", "Where it comes from"), ("recieve", "Spelled wrong on purpose")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("serendipity", Card("noun", "Finding good things by luck"), "Enter", "Looks it up"),
    scene("serendipty", Rows(&[("serendipity", "Did you mean"), ("serendipitous", "Did you mean")], 0), "Enter", "Offers what is spelled alike"),
];
