//! Its page in the help, and the small moving picture at the top of it.

use crate::help::Page;
use crate::help::demo::{Scene, Show, scene};

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Whatever plays or is heard: music, videos and films, podcasts, calls, and any other program that makes sound, such as a game. With its picture, how far it is, and how loud.", "The one that plays now comes first. Each can be made louder, quieter or silent on its own, a browser tab as well.", "Under Calls you also see which program listens to your microphone right now."],
    tries: &[("pause", "From the first page"), ("play", "And on again")],
    keys: &[("Enter", "Play or pause; mute what cannot pause"), ("Tab", "Music, videos, podcasts, calls or other sound"), ("Ctrl+Right", "Next; Left for the one before"), ("Ctrl+Up", "Louder; Down for quieter"), ("Shift+Right", "Ahead 10 seconds; Left to go back")],
    filters: "",
    network: "Some players only give an address for the cover; it is fetched from there. Turn that off in the settings.",
    more: &[],
    at_home: true,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("", Show::Player("Morning light", "A video in the browser"), "Enter", "Plays or pauses"),
    scene("", Show::Player("Episode 12", "A podcast"), "Ctrl+Right", "Goes to the next"),
];
