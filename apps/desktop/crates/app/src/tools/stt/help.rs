//! Help guide and demo scenes for the Speech-to-Text tool.

use crate::help::demo::Show::Rows;
use crate::help::demo::{Scene, scene};
use crate::help::{HERE, Page};

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &[
        "Choose a local speech model and a microphone or system audio. Linux can also capture one application or combine inputs when supported.",
        "Drag to select text. Copy and close returns to your application so you can paste when ready. More opens translation, lookup and other actions.",
    ],
    tries: &[],
    keys: &[
        ("zeph dictate", "Run twice from a shortcut to record, then copy and close"),
        ("Space", "Start or stop live speech recognition"),
        ("Ctrl+C", "Copy selected words (or full transcript)"),
        ("Ctrl+A", "Select all words in the transcript"),
        ("Enter", "Copy selected or full transcript"),
        ("Esc", "Clear word selection, or stop listening"),
    ],
    filters: "",
    network: HERE,
    more: &[
        ("Selective sources", &[
            ("Microphone", "Capture from your default microphone or another hardware input"),
            ("System sound", "Transcribe everything playing through your speakers"),
            ("Everything", "Mix microphone and system audio on Linux"),
            ("Per-app", "Choose an active playback stream on Linux"),
        ]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("", Rows(&[("Microphone · TinyASR (EN)", "Press Space to start live speech recognition"), ("Firefox · Application audio", "Transcribe a single running app")], 0), "Space", "Starts live speech transcription"),
];
