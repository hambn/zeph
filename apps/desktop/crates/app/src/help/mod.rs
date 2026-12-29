//! The help: a page for every feature. What it does, how to get there, what
//! to type, which keys work, and what leaves this computer.

pub mod demo;

use crate::{features, prefs};
use crate::item::*;
use crate::launcher::rows::{List, row};
use crate::ui::doc::Block;
use crate::ui::glyphs::Glyph;
use engine::search::{fold, score};
use engine::settings::Settings;
use paint::canvas::Color;

pub(crate) struct Page {
    /// What it is for, a paragraph each.
    pub what: &'static [&'static str],
    /// Something to type, and what it shows.
    pub tries: &'static [(&'static str, &'static str)],
    pub keys: &'static [(&'static str, &'static str)],
    /// What narrows its list.
    pub filters: &'static str,
    /// What is sent, to whom and when.
    pub network: &'static str,
    /// More things to type, under a heading of their own.
    pub more: &'static [(&'static str, &'static [(&'static str, &'static str)])],
    /// Whether all of them are typed on the first page.
    pub at_home: bool,
}

pub(crate) const HERE: &str = "Nothing leaves this computer.";

#[rustfmt::skip]
pub const KEYS: &[(&str, &str, &str)] = &[
    ("Open", "Enter", "Does what the blue button says."),
    ("Second action", "Ctrl+Enter", "Does the action below the blue button."),
    ("All actions", "Ctrl+K", "Every action for the selected thing, with a search of its own. The right mouse button opens the same menu."),
    ("Pick by number", "Alt+1", "Alt with 1 to 9 opens that row at once."),
    ("Complete, or next tab", "Tab", "Takes the grey completion. Enters a feature when its name is typed, and a folder when one is selected. Otherwise moves to the next tab, with Shift to the one before."),
    ("Look inside", "Right", "Moves into the folder shown at the right, or along the applications beside the selected file."),
    ("Select several files", "Space", "Inside a folder. Shift with the arrows selects a range, Ctrl+A everything."),
    ("All features", "F10", "The same menu as the button at the left of the text."),
    ("Settings", "Ctrl+,", "Inside a feature they open at its own page: turn it off, change its keywords, choose its sources. Also the last entry of the menu at the left of the text."),
    ("Read on", "PageDown", "Scrolls what is shown at the right when there is more to read. The mouse wheel does too."),
    ("Results from the web", "Tab", "On a web search, Tab lists what was found here instead of opening the browser."),
    ("Back", "Esc", "One step at a time: menu, text, feature, window."),
    ("This help", "F1", "Inside a feature it opens at the page of that feature. Ctrl+/ and typing ? open it too."),
];
#[rustfmt::skip]
pub const FIRST: &[(&str, &str, &str)] = &[
    ("Clipboard", ";", "Type it first to search what you copied."),
    ("Windows", ">", "Type it first to switch between windows."),
    ("Emoji", ":", "Type it first to find an emoji."),
    ("Maths", "=", "Type it first to calculate."),
    ("Commands", "$", "Type it first to run a line in your terminal. What ran before is listed below."),
];
pub const TRY: &[(&str, &str)] = &[
    ("15% of 80", "Answers as you type"),
    ("night light", "A page of the desktop's own settings"),
    ("navy on #ffcc4d", "How well two colours read"),
    ("time in tokyo", "Time zones"),
    ("50 usd in eur", "Currencies"),
    ("sin(x), cos(x)", "Graphs"),
    ("#3f7cf4", "Colours"),
    ("define serendipity", "Meanings"),
    ("good morning to persian", "Translation"),
    ("yt lo-fi", "Search a site: yt, gh, w, maps and more"),
    ("kill firefox", "End a program"),
    ("brightness 50", "Dim the screens"),
    ("~/", "Walk through folders"),
];

/// The help, as a list.
pub fn list(q: &str) -> List {
    let q = fold(q);
    let (mut rows, mut heads): List = Default::default();
    let mut part = |head: &str, list: Vec<Row>| {
        let v: Vec<Row> = list.into_iter().filter(|r| q.is_empty() || score(&q, &fold(&r.title)) >= 40.0 || fold(&r.note).contains(&q)).collect();
        if !v.is_empty() {
            heads.push((rows.len(), head.to_string()));
            rows.extend(v);
        }
    };
    part("Features", MODES.iter().map(|m| {
        let mut r = row(format!("mode:{}", m.name), Icon::Line(m.glyph, m.color), m.name, m.what, What::Mode(m.mode));
        r.side = format!("Ctrl+{}", m.key.to_ascii_uppercase());
        r
    }).collect());
    let keys = |list: &[(&str, &str, &str)], g: Glyph| list.iter().map(|(n, k, t)| {
        let mut r = row("", Icon::Line(g, Color::rgb(0x9aa4b2)), *n, "", What::Help((*k).into(), (*t).into()));
        r.side = (*k).into();
        r
    }).collect::<Vec<_>>();
    part("Keys", keys(KEYS, Glyph::Keyboard));
    part("First characters", keys(FIRST, Glyph::Bolt));
    part("Things to type", TRY.iter().map(|(t, n)| row("", Icon::Line(Glyph::Text, Color::rgb(0x9aa4b2)), *t, *n, What::Try(Mode::Home, (*t).into()))).collect());
    (rows, heads)
}

/// The page about a feature.
pub fn page(set: &Settings, on: bool, mode: Mode) -> Vec<Block> {
    let (Some(f), Some(m)) = (features::of(mode), mode.about()) else { return Vec::new() };
    let p = f.page();
    let mut v = vec![Block::Title(m.name.into(), None)];
    if demo::has(mode) {
        v.push(Block::Demo(mode));
    }
    v.extend(p.what.iter().map(|t| Block::Text((*t).into())));
    if !on {
        v.push(Block::Note("This feature is turned off in the settings.".into()));
        return v;
    }
    v.push(Block::Head("Open it".into()));
    let mut open = vec![(format!("Ctrl+{}", m.key.to_ascii_uppercase()), "From anywhere in Zeph, and again to leave".to_string())];
    if let Some(first) = f.opens() {
        open.push((first.to_string(), "As the first character".into()));
    }
    if prefs::on(set, "home.keywords") {
        let words = prefs::list(set, &format!("{}.words", m.id()));
        if let Some(w) = words.first() {
            let rest = words[1..].iter().map(|w| format!("“{w}”")).collect::<Vec<_>>().join(", ");
            open.push((format!("{w} …"), if rest.is_empty() { "This and a space, then what you look for".into() } else { format!("This and a space, then what you look for. Also {rest}") }));
        }
    }
    v.push(Block::Keys(open));
    let mut tries = |head: &str, list: &[(&str, &str)]| {
        if list.is_empty() {
            return;
        }
        v.push(Block::Head(head.into()));
        v.push(Block::Tries(list.iter().map(|(t, n)| {
            // Some only make sense from the first page.
            let there = ["d ", "s ", "dictionary ", "tr "].iter().any(|w| t.starts_with(w)) || head.contains("first page") || n.to_lowercase().contains("first page") || n.starts_with("The same") || n.starts_with("Or as") || p.at_home;
            let to = if there { Mode::Home } else if head == "Graph" { Mode::Graph } else { mode };
            (t.to_string(), n.to_string(), Act::Type(to, t.to_string()))
        }).collect()));
    };
    tries("Try", p.tries);
    p.more.iter().for_each(|k| tries(k.0, k.1));
    v.push(Block::Head("Keys".into()));
    v.push(Block::Keys(p.keys.iter().map(|(k, t)| (k.to_string(), t.to_string())).collect()));
    if !p.filters.is_empty() {
        v.push(Block::Head("Filters".into()));
        v.push(Block::Text(p.filters.into()));
    }
    v.push(Block::Head("What is sent".into()));
    v.push(Block::Text(p.network.into()));
    v
}

/// One of the general keys, with what goes with it.
pub fn key(name: &str, keys: &str, more: &str) -> Vec<Block> {
    vec![Block::Title(name.into(), None), Block::Keys(vec![(keys.replace("Alt+1", "Alt+1 … Alt+9"), if keys.len() == 1 { "Type it first" } else { "Press it" }.into())]), Block::Text(more.into())]
}

/// The button that leads to a feature's settings.
pub fn settings(m: Mode) -> Option<Action> {
    m.about().map(|m| action(Glyph::Gear, format!("{} settings", m.name), "Ctrl+,", Act::Settings(m.id())))
}

/// The button that leads to a feature's page.
pub fn link(m: Mode) -> Option<Action> {
    m.about().map(|m| action(Glyph::Help, format!("How {} works", m.name.to_lowercase()), "", Act::Learn(m.mode)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_feature_has_a_page() {
        for f in features::ALL {
            let name = f.about().name;
            assert!(f.about().mode == Mode::Playing || !f.page().more.is_empty(), "{name}");
        }
    }

    #[test]
    fn examples_have_answers() {
        for (m, head, list) in features::ALL.iter().flat_map(|f| f.page().more.iter().map(move |k| (f.about().mode, k.0, k.1))) {
            for (t, _) in list {
                let good = match (m, head) {
                    (Mode::Convert, "Units" | "Time") => engine::convert::answer(t).is_some() || engine::convert::Clocks::read(t).is_some(),
                    (Mode::Colors, "Two of them") => crate::features::colours::list::pair(t).is_some(),
                    (Mode::Colors, _) => engine::colors::Shade::read(t).is_some(),
                    _ => true,
                };
                assert!(good, "{t}");
            }
        }
    }
}
