//! Its page in the help, and what is shown of it moving.

use crate::help::Page;
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::Rows;

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Opens a search in your browser, on the site you use most or on any of the others.", "Press Tab to have the results listed here instead, with a preview of the selected page: its text and one picture. Nothing on the page is run, so no scripts and no trackers in it."],
    tries: &[("s rust book", "One letter and a space"), ("yt lo-fi", "A site’s own search: yt, gh, wiki, maps and more"), ("gh wayland", "GitHub")],
    keys: &[("Tab", "Show the results here"), ("Enter", "Open in the browser"), ("Ctrl+C", "Copy the link"), ("PageDown", "Read on in the preview")],
    filters: "A site (github.com) or a time (today, week, month, year), then Tab. “site:github.com” works as well.",
    network: "What you typed goes to the search service when you press Tab or Enter, never before. A preview asks the page’s own site for it, as a browser would. Both can be turned off in the settings.",
    more: &[
        ("Sites", &[("wiki black holes", "Wikipedia"), ("maps cafe", "Maps"), ("yt how to juggle", "YouTube"), ("gh launcher", "GitHub"), ("rust site:github.com", "Only on one site")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("rust book", Rows(&[("Search for rust book", "Your usual site"), ("On GitHub", "gh"), ("On YouTube", "yt")], 0), "Tab", "Lists the results here"),
    scene("gh wayland", Rows(&[("wayland", "Search GitHub")], 0), "Enter", "Opens it in the browser"),
];
