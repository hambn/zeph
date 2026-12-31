//! Help guide and demo scenes for the OCR tool.

use crate::help::demo::Show::Rows;
use crate::help::demo::{Scene, scene};
use crate::help::{HERE, Page};

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &[
        "Reads text from pictures, PDFs, videos, office documents, the clipboard, or a cropped capture of your current screen.",
        "Drag to select text in the document. Original shows the image and its detected lines. More opens translation, lookup, cropping and other actions.",
    ],
    tries: &[("capture", "Capture & crop the current screen"), ("paste", "Read an image or file from the clipboard")],
    keys: &[
        ("Ctrl+V", "Read image or file from clipboard"),
        ("Ctrl+A", "Select all detected text lines"),
        ("Enter", "Copy selected text, or read full image while cropping"),
        ("Esc", "Clear selection or go back"),
    ],
    filters: "",
    network: HERE,
    more: &[
        ("Ways to start", &[
            ("capture", "Capture the current screen, drag to crop, and select text"),
            ("paste", "Read an image or file currently on the clipboard"),
            ("~/Pictures/receipt.png", "Type a path to read any image, PDF, video or document"),
        ]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("capture", Rows(&[("Capture & crop screen", "Drag to crop and select text directly"), ("Paste image or file", "Read from clipboard (Ctrl+V)")], 0), "Enter", "Captures screen to crop & read"),
    scene("invoice", Rows(&[("invoice-2026.png", "Pictures"), ("invoice-scan.pdf", "Documents")], 0), "Enter", "Opens and highlights detected text"),
];
