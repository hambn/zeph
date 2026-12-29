//! Its page in the help, and what is shown of it moving.

use crate::help::{HERE, Page};
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::Shades;

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Reads a colour in any way of writing it, and gives it in every other. Shows its shades, and how well text in it can be read on another colour.", "The pipette takes a colour from anywhere on the screen."],
    tries: &[("#3f7cf4", "By code"), ("teal", "By name"), ("navy on #ffcc4d", "Two, to compare")],
    keys: &[("Enter", "Copy its code"), ("Ctrl+Shift+P", "Pick from the screen"), ("Ctrl+Enter", "Compare the next with this one")],
    filters: "",
    network: HERE,
    more: &[
        ("Every way to write one", &[("rgb(63, 124, 244)", "Red, green and blue"), ("hsl(217 89% 60%)", "Hue"), ("oklch(0.6 0.2 260)", "As the eye sees it"), ("rebeccapurple", "By name"), ("#3f7", "Short")]),
        ("Two of them", &[("white on teal", "Can it be read"), ("#111 on #eee", "By code")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("teal", Shades(0x008080, "#008080"), "Enter", "Copies its code"),
    scene("#ffcc4d", Shades(0xffcc4d, "#FFCC4D"), "Ctrl+Shift+P", "Takes one from the screen"),
];
