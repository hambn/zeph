//! Its page in the help, and what is shown of it moving.

use crate::help::Page;
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::Rows;

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Your own links and texts, each under a word. Type the word on the first page: a link opens, a text is copied.", "To keep one, type a word and then the text here, or choose “Keep in Library” on something you copied.", "A link may have %s where words belong, so “jira login bug” can search your own tracker. In a text, {date}, {day}, {time} and {clipboard} are filled in when it is used."],
    tries: &[("mail me@example.org", "Keeps the address as “mail”"), ("wiki https://wiki.example.org/?q=%s", "A search of your own")],
    keys: &[("Enter", "Open the link, or copy the text"), ("Ctrl+C", "Copy the link"), ("Ctrl+Delete", "Drop it")],
    filters: "",
    network: "Nothing leaves this computer, except for the links you open.",
    more: &[
        ("More", &[("sig Best regards,", "A text you write often"), ("today {date}", "Filled in when it is used"), ("quote “{clipboard}”", "Around what you copied"), ("gh1 https://github.com/search?q=%s", "Words go where %s is")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("mail me@example.org", Rows(&[("Keep as “mail”", "me@example.org")], 0), "Enter", "Keeps it"),
    scene("mail", Rows(&[("mail", "me@example.org")], 0), "Enter", "Copies it, from the first page too"),
];
