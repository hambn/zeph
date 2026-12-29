//! Its page in the help, and what is shown of it moving.

use crate::help::Page;
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::Card;

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Puts a text in another language. The languages you use move to the top, and the language you write in is noticed by itself.", "Click a language on the card to change it, or the arrows between the two to turn the direction around.", "A machine translates. For a single word, other meanings are listed beside it when they are known."],
    tries: &[("good morning to persian", "From the first page"), ("translate thank you into japanese", "The same, in full")],
    keys: &[("Enter", "Translate, then copy the translation"), ("Up", "Choose the language")],
    filters: "",
    network: "The text goes to MyMemory, or to your own LibreTranslate server if you set one. Only when you ask for a translation, never as you type. MyMemory takes about 5,000 characters a day.",
    more: &[
        ("From the first page", &[("t good night", "A keyword and a space"), ("where is the station in italian", "With its language")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("good morning", Card("English to Spanish", "Buenos días"), "Enter", "Copies the translation"),
    scene("thank you to french", Card("English to French", "Merci"), "Enter", "Copies the translation"),
];
