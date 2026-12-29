//! What the moment suggests: what plays, what was copied or downloaded, and
//! things worth trying.

use crate::item::{Act, Action, Icon, Mode, Row, What, action};
use crate::launcher::App;
use crate::launcher::rows::{self, row};
use crate::prefs;
use crate::tools::convert::list::converted;
use crate::tools::playing;
use crate::ui::glyphs::Glyph;
use engine::clips::Kind;
use engine::files::Item;
use engine::time;
use paint::canvas::Color;

const TIPS: [(Mode, &str, &str); 16] = [
    (Mode::Library, "l mail me@example.org", "Keeps a text or a link under a word"),
    (Mode::System, "night light", "Opens that page of the desktop's settings"),
    (Mode::Convert, "time in tokyo", "What time it is anywhere"),
    (Mode::Maths, "x^2 - 5x + 6 = 0", "Solves equations"),
    (Mode::Dictionary, "d monarch", "Straight into the dictionary"),
    (Mode::Convert, "12 kg to lb", "Units, money and time zones"),
    (Mode::Maths, "g sin(x) / x", "Draws functions"),
    (Mode::Translate, "t good morning", "Straight into the translator"),
    (Mode::Colors, "#ff6363", "Shades, contrast and names"),
    (Mode::Files, "~/", "Walks through your folders"),
    (Mode::Maths, "15% of 240", "Percentages, as you would say them"),
    (Mode::Files, "f .pdf ", "Only files of one type"),
    (Mode::Web, "yt lofi", "Searches YouTube directly"),
    (Mode::Emoji, ":", "Finds emoji by what they mean"),
    (Mode::Convert, "days until 1 january", "Counts between dates"),
    (Mode::Clipboard, ";", "What you copied before"),
];

fn idea(id: impl Into<String>, icon: Icon, title: String, note: impl Into<String>, acts: Vec<Action>) -> Row {
    row(id, icon, title, note, What::Idea(acts))
}

pub(super) fn short(t: &str, most: usize) -> String {
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > most { t.chars().take(most).collect::<String>().trim_end().to_string() + "…" } else { t }
}

/// What can be done with what was just copied.
fn copied(a: &App) -> Option<Row> {
    let c = a.tools.clipboard.clips.list.iter().max_by_key(|c| c.time).filter(|c| time::now().saturating_sub(c.time) < 600)?;
    let note = "Just copied";
    let id = format!("copied:{}", c.id);
    let line = |g, k| Icon::Line(g, Color::rgb(k));
    let tool = |m: Mode, title: String, text: String| {
        let m = m.about().filter(|m| a.world.has(m.mode))?;
        Some(idea(id.clone(), Icon::Line(m.glyph, m.color), title, note, vec![action(m.glyph, m.name, "Enter", Act::Type(m.mode, text))]))
    };
    let t = c.text.trim();
    match c.kind {
        Kind::Link => {
            let bare = t.split("://").nth(1).unwrap_or(t).trim_start_matches("www.");
            Some(idea(id, line(Glyph::Link, 0x60a5fa), format!("Open {}", short(bare, 40)), note, vec![action(Glyph::Open, "Open in browser", "Enter", Act::Url(t.into()))]))
        }
        Kind::Color => tool(Mode::Colors, format!("Look at {t}"), t.into()),
        Kind::Files => {
            let f: Vec<String> = t.lines().map(String::from).collect();
            let name = f.first()?.trim_end_matches('/').rsplit('/').next()?.to_string();
            let icon = rows::file_row(Item::at(&f[0]).unwrap_or_else(|| Item::new(f[0].clone(), false))).icon;
            Some(idea(id, icon, if f.len() > 1 { format!("Open {} files", f.len()) } else { format!("Open {name}") }, note, vec![action(Glyph::Open, "Open", "Enter", Act::Open(f))]))
        }
        Kind::Text => {
            if t.len() < 60 && a.world.has(Mode::Convert)
                && let Some(r) = converted(a, t) {
                    return tool(Mode::Convert, format!("{} = {}", short(t, 24), r.title), t.into());
                }
            let words = t.split_whitespace().count();
            let foreign = engine::net::guess(t).is_some_and(|l| l != "en");
            let plain = t.chars().all(|c| c.is_alphabetic() || " ’'-,.!?".contains(c));
            if foreign && t.len() < 2000 {
                tool(Mode::Translate, format!("Translate “{}”", short(t, 34)), t.into())
            } else if words == 1 && plain && t.is_ascii() && t.len() > 2 && t.len() < 24 {
                tool(Mode::Dictionary, format!("Look up “{t}”"), t.into())
            } else if t.len() < 200 {
                tool(Mode::Web, format!("Search the web for “{}”", short(t, 30)), t.into())
            } else {
                None
            }
        }
        _ => None,
    }
}

/// What the moment suggests, and with room to spare, things worth knowing.
pub(super) fn ideas(a: &App, most: usize) -> Vec<Row> {
    let mut v = Vec::new();
    let from = |k: &str| !prefs::off(&a.world.set, "home.from", k);
    if a.world.has(Mode::Playing) && from("What is playing") {
        v.extend(playing::list::current(a));
    }
    if a.world.has(Mode::Clipboard) && from("What was copied") {
        v.extend(copied(a));
    }
    if let Some((i, t)) = a.tools.files.download.as_ref().filter(|d| from("Downloads") && time::now().saturating_sub(d.1) < 1800) {
        let mut r = rows::file_row(i.clone());
        r.note = format!("Downloaded {}", time::ago(*t, &a.world.zone));
        v.push(r);
    }
    v.truncate(most);
    let tips: Vec<_> = TIPS.iter().filter(|t| a.world.has(t.0) && from("Things to try")).collect();
    if !tips.is_empty() {
        for k in 0..most - v.len() {
            let (m, t, what) = tips[(a.world.opened * 3 + k) % tips.len()];
            let Some(m) = m.about() else { continue };
            v.push(idea(format!("try:{t}"), Icon::Line(m.glyph, m.color), t.trim().to_string(), *what, vec![action(m.glyph, "Try it", "Enter", Act::Type(Mode::Home, t.to_string()))]));
        }
    }
    v
}
