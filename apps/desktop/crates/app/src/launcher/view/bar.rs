//! The bar at the top: the tool, the filters and the text.

use super::{BAR, SIDE, TOP, WIDE};
use crate::{tools, prefs};
use crate::item::{Mode, What};
use crate::launcher::{App, Hit, Over, filters};
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, MUTED, TEXT};
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::glass::Glass;
use paint::text::{Weight, style};

const FIELD: f32 = 21.0;

/// The button in the field that opens the menu of tools.
pub(super) fn pill(a: &App) -> Rect {
    rect(SIDE + 14.0, TOP + BAR / 2.0 - 17.0, a.pill, 34.0)
}

pub(super) fn face(a: &App) -> (&'static str, Glyph, Color) {
    match a.mode.about() {
        Some(m) => (m.name, m.glyph, m.color),
        None if a.mode == Mode::Help => ("Help", Glyph::Help, Color::rgb(0x9aa4b2)),
        None => ("Search", Glyph::Search, Color(0xd0f0f2f6)),
    }
}

/// A round floating button.
fn button(a: &mut App, c: &mut Canvas, r: Rect, g: Glyph, hit: Hit, on: bool) {
    let hover = a.pointer.at.is_some_and(|m| r.contains(m.0, m.1));
    c.glass(r, &Glass { shadow: 8.0, ..Glass::PILL });
    if on || hover {
        c.fill_round(r, r.h / 2.0, if on { Color(0x30ffffff) } else { Color(0x18ffffff) });
    }
    a.kit.glyphs.center(c, g, r, 18.0, if on || hover { TEXT } else { Color(0xd0f0f2f6) });
    a.pointer.hits.push((r, hit));
}

/// Where the filters stand, between the button and the text.
fn chips(a: &mut App) -> Vec<Rect> {
    let mut x = pill(a).right() + 8.0;
    let mut v = Vec::new();
    for f in &a.filters {
        let w = a.kit.fonts.width(&f.label(), 13.0, Weight::Medium).min(150.0) + 38.0;
        v.push(rect(x, TOP + BAR / 2.0 - 14.0, w, 28.0));
        x += w + 5.0;
    }
    v
}

fn field_x(a: &mut App) -> f32 {
    chips(a).last().map_or(pill(a).right() + 14.0, |r| r.right() + 10.0)
}

/// Whether the tool has filters to offer.
fn filters_here(a: &App) -> bool {
    tools::of(a.mode).is_some_and(|f| f.filtered())
}

/// How far the text has slid to keep the caret in view.
fn slide(a: &mut App, room: f32) -> f32 {
    let w = a.kit.fonts.width(&a.field.text[..a.field.at], FIELD, Weight::Regular);
    (w - room + 4.0).max(0.0)
}

fn field_room(x: f32) -> f32 {
    SIDE + WIDE - 66.0 - x
}

pub fn caret_at(a: &mut App, x: f32) -> usize {
    let x0 = field_x(a);
    let x = x - x0 + slide(a, field_room(x0) - if filters_here(a) { 40.0 } else { 0.0 });
    let line = a.kit.fonts.layout(&a.field.text, FIELD, Weight::Regular, 1.0);
    let mut best = (f32::MAX, 0);
    for (at, byte) in line.glyphs.iter().map(|g| (g.x, g.byte)).chain([(line.width, a.field.text.len())]) {
        if (at - x).abs() < best.0 {
            best = ((at - x).abs(), byte);
        }
    }
    best.1
}

/// A short answer, right where it was asked.
fn said(a: &App) -> Option<String> {
    let t = match &a.list.rows.first()?.what {
        What::Answer(x) if !x.result.contains('\n') => x.result.clone(),
        What::Clock(k) => k.result(a.tools.convert.shift),
        _ => return None,
    };
    (!a.is_home() && a.field.at_end() && !a.field.text.trim().is_empty() && a.list.rows[0].id.strip_prefix("sum:").is_none() && t.chars().count() < 34).then_some(t)
}

pub(super) fn bar(a: &mut App, c: &mut Canvas, p: Rect) {
    let y = p.y + BAR / 2.0;
    let (name, glyph, color) = face(a);
    a.pill = a.kit.fonts.width(name, 14.0, Weight::Medium) + 68.0;
    let r = pill(a);
    let hover = a.pointer.at.is_some_and(|m| r.contains(m.0, m.1)) && matches!(a.menu.over, Over::None);
    c.fill_round(r, 17.0, Color(if hover { 0x28ffffff } else { 0x17ffffff }));
    c.stroke_round(r, 17.0, 1.0, Fill::Down(Color(0x2affffff), Color(0x0cffffff)));
    pill_face(a, c, r, name, glyph, color);
    a.pointer.hits.push((r, Hit::Tools));
    for (i, r) in chips(a).into_iter().enumerate() {
        let hover = a.pointer.at.is_some_and(|m| r.contains(m.0, m.1)) && matches!(a.menu.over, Over::None);
        let f = a.filters[i].clone();
        c.fill_round(r, 14.0, a.kit.accent.fade(if hover { 0.5 } else { 0.32 }));
        c.stroke_round(r, 14.0, 1.0, Fill::Down(Color(0x30ffffff), Color(0x10ffffff)));
        a.kit.glyphs.draw(c, if hover { Glyph::Close } else { f.glyph() }, r.x + 9.0, r.y + 6.5, 15.0, Color(0xd0f0f2f6));
        a.kit.line(c, r.x + 28.0, r.y + 14.0, r.w - 34.0, &f.label(), 13.0, Weight::Medium, TEXT);
        a.pointer.hits.push((r, Hit::Chip(i)));
    }
    let x = field_x(a);
    let hint = match a.mode {
        Mode::Home => &prefs::get(&a.world.set, "home.hint").to_string(),
        Mode::Help => "Search the help",
        m => m.about().map_or("", |m| m.hint),
    };
    let room = field_room(x) - if filters_here(a) { 40.0 } else { 0.0 };
    a.pointer.hits.push((rect(x - 8.0, p.y, room + 8.0, BAR), Hit::Field));
    let view = rect(x - 1.0, p.y, room + 2.0, BAR);
    let off = slide(a, room);
    let base = y + a.kit.fonts.cap(FIELD, Weight::Regular) / 2.0;
    c.clipped(view, |c| {
        if a.field.text.is_empty() {
            a.kit.line(c, x, y, room, hint, FIELD, Weight::Regular, FAINT);
        }
        let line = a.kit.fonts.layout(&a.field.text, FIELD, Weight::Regular, c.scale);
        let k = c.scale;
        let at = |b: usize| line.glyphs.iter().filter(|g| g.byte >= b).map(|g| g.x).fold(f32::MAX, f32::min).min(line.width) / k;
        let r = a.field.range();
        if !r.is_empty() {
            let (s, e) = (at(r.start), at(r.end));
            c.fill_round(rect(x - off + s, y - 14.0, e - s, 28.0), 4.0, a.kit.accent.fade(0.55));
        }
        let end = a.kit.fonts.draw(c, x - off, base, &a.field.text, style(FIELD, Weight::Regular, TEXT));
        if let Some(t) = said(a) {
            a.kit.line(c, x - off + end + 14.0, y, (room - end - 14.0).max(0.0), &t, FIELD, Weight::Regular, a.kit.accent.mix(Color::WHITE, 0.3));
        }
        if let Some(g) = a.ghost() {
            a.kit.line(c, x - off + end, y, (room - end).max(0.0), &g, FIELD, Weight::Regular, FAINT);
        }
        let quiet = !matches!(a.menu.over, Over::None) || a.browser.as_ref().is_some_and(|b| b.focus);
        if a.caret_on() && !quiet {
            let cx = x - off + at(a.field.at);
            c.fill_round(rect(cx.round(), y - 13.0, 2.0, 26.0), 1.0, a.kit.accent.mix(Color::WHITE, 0.35));
        }
    });
    // What Tab would do, where the text leaves room for it.
    let told = said(a).is_some();
    let word = a.last_word();
    let filter = word.and_then(|w| filters::maybe(a, &w).map(|f| f.label()).or_else(|| filters::tab(a, &w).map(|i| a.tabs[i].clone())));
    let word = a.named_mode().and_then(|m| m.about()).map(|m| m.name.to_string());
    if let Some(name) = word.or(filter).filter(|_| !told) {
        let end = x + a.kit.fonts.width(&a.field.text, FIELD, Weight::Regular) + 120.0;
        let right = p.right() - if filters_here(a) { 106.0 } else { 66.0 };
        let w = a.kit.fonts.width(&name, 13.5, Weight::Regular);
        if right - w - 60.0 > end {
            a.kit.right(c, right, y, 200.0, &name, 13.5, Weight::Regular, MUTED);
            let key = if a.word_for(&a.field.text).is_some() { "Space" } else { "Tab" };
            a.kit.keys(c, right - w - 8.0, y, key, MUTED);
        }
    }
    if filters_here(a) {
        button(a, c, rect(p.right() - 14.0 - 74.0, y - 17.0, 34.0, 34.0), Glyph::Filter, Hit::Filters, !a.filters.is_empty());
    }
    button(a, c, rect(p.right() - 14.0 - 34.0, y - 17.0, 34.0, 34.0), Glyph::Help, Hit::Help, a.mode == Mode::Help);
}

pub(super) fn pill_face(a: &mut App, c: &mut Canvas, r: Rect, name: &str, glyph: Glyph, color: Color) {
    let y = r.y + r.h / 2.0;
    a.kit.glyphs.draw(c, glyph, r.x + 11.0, y - 9.0, 18.0, color);
    let w = a.kit.line(c, r.x + 38.0, y, 200.0, name, 14.0, Weight::Medium, TEXT);
    a.kit.glyphs.draw(c, Glyph::Down, r.x + 38.0 + w + 6.0, y - 5.5, 12.0, MUTED);
}
