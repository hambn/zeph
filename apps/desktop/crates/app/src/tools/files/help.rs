//! Its page in the help, and what is shown of it moving.

use crate::help::{HERE, Page};
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::Rows;

const WHERE: &str = if cfg!(windows) {
    "Finds files and folders by name, on every drive of this computer and in WSL while it runs, hidden ones too: yours first, then those of programs and Windows. Before you type it lists your places and what you opened lately."
} else {
    "Finds files and folders by name, on this whole computer and the drives you mounted, hidden ones too: yours first, then those of programs and the system. Before you type it lists your places and what you opened lately."
};

const DROP: &str = if cfg!(windows) {
    "A folder window of Windows moves them if it is on the same disk, and copies them otherwise; hold Ctrl to always copy. While you drag, Zeph steps out of the way, and it comes back if you let go where nothing takes them."
} else {
    "Whether they are copied or moved is up to that window, and most ask or let you hold Ctrl to copy. While you drag, Zeph steps out of the way, and it comes back if you let go where nothing takes them."
};

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &[WHERE, "Next come files whose details fit: who made a song or a document, its title and album, when a photo was taken, and with which camera. Zeph reads them beforehand, when the computer has nothing else to do, and keeps them here.", "Last it looks for your words inside texts, PDFs, and documents of Word, Excel, PowerPoint and LibreOffice. That happens only while you search and stops when you type on or close. The settings of the system are read as well, and here also programs when little was found. What you looked for is marked. It can be turned off in the settings.", "Words in pictures are found too, once you turn that on in the settings of Files: in screenshots and photos, scanned PDFs, films, and pictures inside documents. A small model that you download there reads them beforehand, slowly and only when the computer has nothing else to do. What it could not see clearly may be missing or a letter off.", "Several files can be picked at once, in the list or in a folder entered at the right, and then opened, copied or deleted together. Drag a file, or all that are picked, into another window to put them there: a folder, a mail, a web page.", DROP],
    tries: &[("report .pdf", "Only PDF files"), ("photo >10mb", "Larger than 10 MB"), ("~/", "Walk through folders"), ("invoice 2024", "Several words, in any order")],
    keys: &[("Enter", "Open with the usual application"), ("Right", "Choose another application, or enter the folder"), ("Tab", "Take the word as a filter, or enter the folder"), ("Shift+Down", "Pick the next as well, or click with Shift"), ("Ctrl+Space", "Pick or leave out one, or click with Ctrl"), ("Ctrl+A", "Twice: pick all that were found"), ("Esc", "Pick nothing again"), ("Space", "In a folder: pick it as well")],
    filters: "A type (.docx), a place (downloads), a time (today, week, month, year) or a size (>10mb). Types and sizes are taken as you type a space; the others with Tab. The button at the end of the field lists them all.",
    network: HERE,
    more: &[
        ("By kind", &[("invoice .pdf", "One type"), ("holiday .jpg", "Pictures"), (".zip", "All archives")]),
        ("By time and size", &[("notes today", "Changed today"), ("report week", "In the last seven days"), ("video >500mb", "Large ones"), ("log <10kb", "Small ones")]),
        ("Details", &[("bowie heroes", "A song, whatever its file is called"), ("canon june 2023", "Photos by camera and by month"), ("photos paris 2022", "A folder and a detail, mixed as you like")]),
        ("Inside files", &[("call the plumber", "Files with all these words in them"), ("\"pay the rent\"", "Exactly these words, one after the other"), ("port=4500", "Signs count too: = \" ' ? ! ; and all others"), ("total .xlsx", "Only in spreadsheets"), ("error 404 .png", "Only in pictures, if they are read")]),
        ("By place", &[("trips rome", "What is in Trips/Rome"), ("setup downloads", "Then Tab: only in Downloads"), ("~/Documents/", "Walk through a folder"), (if cfg!(windows) { "C:/" } else { "/etc/" }, "Anywhere on the disk")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("report .pdf", Rows(&[("Report 2025.pdf", "Documents"), ("Report draft.pdf", "Downloads")], 0), "Enter", "Opens it"),
    scene("photo >10mb week", Rows(&[("Photo of the lake.raw", "24 MB, yesterday"), ("Photos.zip", "310 MB, Monday")], 1), "Tab", "Takes a word as a filter"),
    scene("canon june", Rows(&[("IMG_4021.jpg", "14 June 2023 · Canon EOS R5"), ("IMG_4022.jpg", "14 June 2023 · Canon EOS R5")], 0), "Enter", "Finds photos by their details"),
    scene("holiday .jpg", Rows(&[("Holiday 1.jpg", "Pictures"), ("Holiday 2.jpg", "Pictures")], 0), "Shift+Down", "Picks both, to drag or open them"),
    scene("~/Doc", Rows(&[("Documents", "Folder"), ("Docker", "Folder")], 0), "Tab", "Enters the folder"),
];
