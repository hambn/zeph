//! Help guide and demo scenes for the Speech-to-Text tool.

use crate::help::demo::Show::Rows;
use crate::help::demo::{Scene, scene};
use crate::help::{HERE, Page};

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &[
        "Live offline speech recognition powered by Telegram TinyASR (~32 MB per pack). Transcribe your microphone, system audio, any single running application, or everything at once.",
        "Toggle Direct input to hide Zeph while listening and type recognized speech directly into the focused input field, or keep it open to review the transcript, click or drag to select words, and Copy, Insert, Translate, Define or Web search them.",
    ],
    tries: &[],
    keys: &[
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
            ("Everything", "Mix microphone and system sound simultaneously"),
            ("Per-app", "Pick any running audio app (Firefox, Discord, Spotify, etc.) from the top bar"),
        ]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("", Rows(&[("Microphone · TinyASR (EN)", "Press Space to start live speech recognition"), ("Firefox · Application audio", "Transcribe a single running app")], 0), "Space", "Starts live speech transcription"),
];
