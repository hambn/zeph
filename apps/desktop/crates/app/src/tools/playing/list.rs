//! The list, its chips, and the row and buttons on the first page.

use super::{TABS, kind, program};
use crate::item::*;
use crate::launcher::{App, Hit, rows};
use crate::ui::glyphs::Glyph;
use crate::ui::kit::TEXT;
use engine::search::{fold, score};
use host::system::Player;
use paint::canvas::{Canvas, Color, rect};

/// The chips above the list.
pub fn tabs() -> Vec<String> {
    TABS.iter().map(|t| t.0.to_string()).collect()
}

/// Said when the list is empty and nothing was typed.
pub fn empty(tab: usize) -> &'static str {
    ["Nothing plays, and no program is heard", "No music plays", "No video plays", "No podcast plays", "No call is on", "No other program is heard"][tab.min(5)]
}

/// Words on the first page that mean what plays now.
pub fn answer(a: &App, text: &str, out: &mut Vec<Row>) {
    if a.world.has(Mode::Playing) && matches!(&*text.to_lowercase(), "play" | "pause" | "stop music" | "resume") {
        out.extend(rows(a, "").into_iter().take(1));
    }
}

/// The players that fit the words and the chip.
pub fn rows(a: &App, q: &str) -> Vec<Row> {
    let q = fold(q);
    let fits = |p: &Player| q.is_empty() || [p.title.as_str(), &p.artist, &p.name, kind(a, p).name()].iter().any(|t| score(&q, &fold(t)) >= 40.0);
    let only = TABS.get(a.tab).and_then(|t| t.1).filter(|_| a.mode == Mode::Playing);
    let fits = |p: &Player| fits(p) && only.is_none_or(|k| k == kind(a, p));
    (0..a.tools.playing.list.len()).filter(|i| fits(&a.tools.playing.list[*i])).filter_map(|i| row(a, i)).collect()
}

/// One player or sound as a row.
pub fn row(a: &App, i: usize) -> Option<Row> {
    a.tools.playing.list.get(i).map(|p| {
        let what = kind(a, p);
        let own = program(a, p);
        let app = match own {
            Some(i) => Icon::Theme(vec![i.icon.clone()]),
            None => Icon::Line(what.glyph(), Mode::Playing.about().map_or(Color::WHITE, |m| m.color)),
        };
        let icon = if p.art.is_empty() { app } else { Icon::File(p.art.clone(), vec![own.map_or(&p.entry, |i| &i.icon).clone(), "audio-x-generic".into()]) };
        let by = if !p.artist.is_empty() {
            format!("{} · {}", p.artist, p.name)
        } else if p.stream_only {
            match p.title.as_str() {
                _ if p.mic && p.volume.is_none() => "Listens to the microphone".into(),
                _ if p.mic => "Heard, and listens to the microphone".into(),
                _ => "Makes sound".into(),
            }
        } else {
            format!("{} · {}", what.name(), p.name)
        };
        let mut r = rows::row(format!("player:{}", p.id), icon, if p.title.is_empty() { p.name.clone() } else { p.title.clone() }, by, What::Player(i));
        r.side = if p.muted { "Muted" } else if p.stream_only { what.name() } else if p.playing { "Playing" } else { "Paused" }.into();
        r
    })
}

/// What the first page shows: what plays, or else something that can go on.
pub fn current(a: &App) -> Option<Row> {
    let list = &a.tools.playing.list;
    let i = list.iter().position(|p| p.playing).or_else(|| list.iter().position(|p| !p.title.is_empty()));
    i.and_then(|i| row(a, i))
}

/// Previous, pause and next at the end of a row, leftwards from `right`.
/// Gives back where they begin.
pub fn buttons(a: &mut App, c: &mut Canvas, n: usize, y: f32, mut right: f32) -> f32 {
    let Some(p) = a.tools.playing.list.get(n).cloned() else { return right };
    for (g, what) in [(Glyph::Next, "Next"), (if p.playing { Glyph::Pause } else { Glyph::Play }, "PlayPause"), (Glyph::Prev, "Previous")] {
        right -= 32.0;
        let b = rect(right, y - 16.0, 32.0, 32.0);
        let on = a.pointer.at.is_some_and(|m| b.contains(m.0, m.1));
        if on {
            c.fill_round(b, 16.0, Color(0x20ffffff));
        }
        a.kit.glyphs.center(c, g, b, 17.0, if on { TEXT } else { Color(0xd0f0f2f6) });
        a.pointer.hits.push((b, Hit::Do(a.pointer.doings.len())));
        a.pointer.doings.push(Act::Media(p.id.clone(), what));
    }
    right - 8.0
}

pub fn tabs_of(a: &App) -> Vec<String> {
    if a.tools.playing.list.is_empty() { Vec::new() } else { tabs() }
}
