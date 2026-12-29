//! The panel beside the list: the cover, how far it is, and what can be done.

use crate::item::*;
use crate::launcher::App;
use crate::prefs;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::FAINT;
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::text::Weight;

pub fn details(a: &App, i: usize, d: &mut Details) {
    let Some(p) = a.tools.playing.list.get(i).cloned() else { return };
    d.art = Art::Player(i);
    d.title = if p.title.is_empty() { p.name.clone() } else { p.title.clone() };
    d.about = if p.artist.is_empty() || p.album.is_empty() { p.artist.clone() + &p.album } else { format!("{} — {}", p.artist, p.album) };
    let m = |w| Act::Media(p.id.clone(), w);
    let kind = super::kind(a, &p);
    let said = |v: f64| if p.muted { "muted now".to_string() } else { format!("{:.0}% now", v * 100.0) };
    d.facts.push(("Kind".into(), kind.name().into()));
    if !p.title.is_empty() {
        d.facts.push(("From".into(), p.name.clone()));
    }
    if p.mic {
        d.facts.push(("Microphone".into(), "In use".into()));
    }
    if p.stream_only {
        if let (Some(v), Some(n)) = (p.volume, p.stream) {
            d.acts.push(action(if p.muted { Glyph::Volume } else { Glyph::Mute }, if p.muted { "Let it be heard" } else { "Mute" }, "Enter", Act::Sound(n, v, "Mute")));
            d.acts.push(action(Glyph::Volume, format!("Louder ({})", said(v)), "Ctrl+Up", Act::Sound(n, v, "Louder")));
            d.acts.push(action(Glyph::Volume, "Quieter", "Ctrl+Down", Act::Sound(n, v, "Quieter")));
        }
        return;
    }
    d.acts.push(action(if p.playing { Glyph::Pause } else { Glyph::Play }, if p.playing { "Pause" } else { "Play" }, "Enter", m("PlayPause")));
    if p.can.0 {
        d.acts.push(action(Glyph::Next, "Next", "Ctrl+Right", m("Next")));
    }
    if p.can.1 {
        d.acts.push(action(Glyph::Prev, "Previous", "Ctrl+Left", m("Previous")));
    }
    if let Some(v) = p.volume {
        // A browser says how loud it is only to the sound server.
        let turn = |w| p.stream.map_or_else(|| m(w), |n| Act::Sound(n, v, w));
        d.acts.push(action(Glyph::Volume, format!("Louder ({})", said(v)), "Ctrl+Up", turn("Louder")));
        d.acts.push(action(Glyph::Volume, "Quieter", "Ctrl+Down", turn("Quieter")));
        if let Some(n) = p.stream {
            d.acts.push(action(if p.muted { Glyph::Volume } else { Glyph::Mute }, if p.muted { "Let it be heard" } else { "Mute" }, "Ctrl+Shift+M", Act::Sound(n, v, "Mute")));
        }
    }
    if p.can.2 {
        d.acts.push(action(Glyph::Next, "Ahead 10 seconds", "Shift+Right", m("Forward")));
        d.acts.push(action(Glyph::Prev, "Back 10 seconds", "Shift+Left", m("Back")));
    }
    d.acts.push(action(Glyph::Window, format!("Open {}", p.name), "Ctrl+Enter", m("Raise")));
    // Ctrl+Enter is the second one in the list.
    let raise = d.acts.pop().unwrap();
    d.acts.insert(1, raise);
}

fn clock(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

pub fn cover(a: &mut App, c: &mut Canvas, i: usize, p: Rect, y: f32) -> f32 {
    let Some(m) = a.tools.playing.list.get(i).cloned() else { return y };
    let glyph = super::kind(a, &m).glyph();
    let size = 150.0;
    let r = rect(p.x + (p.w - size) / 2.0, y - 4.0, size, size);
    let px = (size * c.scale) as usize;
    let art = if m.art.is_empty() || (m.art.starts_with("http") && !prefs::on(&a.world.set, "playing.covers")) { None } else { a.kit.pics.photo(&mut a.kit.work, &m.art, px, px).0 };
    c.shadow(r, 12.0, 22.0, 7.0, Color(0x78000000));
    match art {
        Some(i) => {
            let (iw, ih) = (i.w as f32 / c.scale, i.h as f32 / c.scale);
            c.picture(&i, rect(r.x + (size - iw) / 2.0, r.y + (size - ih) / 2.0, iw, ih), 12.0);
        }
        None => {
            c.fill_round(r, 12.0, Fill::Down(Color::rgb(0x4a3a44), Color::rgb(0x2a2630)));
            a.kit.glyphs.center(c, glyph, r, 60.0, Color(0x90ffffff));
        }
    }
    c.stroke_round(r, 12.0, 1.0, Color(0x24ffffff));
    y + size + 12.0
}

/// How far a player is; drawn below its title.
pub fn progress(a: &mut App, c: &mut Canvas, i: usize, x: f32, w: f32, y: f32) -> f32 {
    let Some(m) = a.tools.playing.list.get(i).cloned().filter(|m| m.length > 0.0) else { return y };
    let at = a.tools.playing.position(i, a.kit.now);
    let bar = rect(x + 44.0, y + 11.0, w - 88.0, 4.0);
    c.fill_round(bar, 2.0, Color(0x24ffffff));
    let done = bar.w * (at / m.length).clamp(0.0, 1.0) as f32;
    c.fill_round(rect(bar.x, bar.y, done.max(4.0), 4.0), 2.0, Color(0xe0ffffff));
    a.kit.right(c, bar.x - 9.0, y + 13.0, 60.0, &clock(at), 11.5, Weight::Regular, FAINT);
    a.kit.line(c, bar.right() + 9.0, y + 13.0, 60.0, &clock(m.length), 11.5, Weight::Regular, FAINT);
    y + 26.0
}
