//! What floats above: menus, questions and short messages.

use super::{BAR, SIDE, TOP, panel};
use super::bar::{face, pill, pill_face};
use crate::item::Mode;
use crate::launcher::{App, Hit, Over};
use crate::ui::field::Field;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, HOVER, LINE, MUTED, TEXT};
use crate::ui::morph::{self, Morph};
use paint::canvas::{Canvas, Color, Rect, rect};
use paint::glass::Glass;
use paint::text::Weight;

/// How far the menu of tools is from the panel's edges, above as at the
/// side; and its rows from its own. Together they put the first of the
/// tools exactly where the button was.
const GAP: f32 = BAR / 2.0 - FEATURE / 2.0 - EDGE;
const EDGE: f32 = 5.0;
const FEATURE: f32 = 42.0;

const ASK: f32 = 390.0;

fn tools_rect(a: &App) -> Rect {
    let h = (a.world.modes.len() + 2).div_ceil(2) as f32 * FEATURE + 2.0 * EDGE;
    rect(SIDE + GAP, TOP + GAP, 478.0, h)
}

/// How large the menu of choices is: with a line to search in when there are many.
fn choices_size(a: &App) -> (f32, f32, f32) {
    let many = a.menu.choices.len() > 5;
    let shown = a.options().len().clamp(1, 9) as f32;
    if many { (340.0, 48.0 + shown * 38.0 + 12.0, 52.0) } else { (if a.menu.choices.iter().any(|x| !x.key.is_empty()) { 340.0 } else { 230.0 }, shown * 38.0 + 14.0, 7.0) }
}

/// Where an open menu is.
pub fn over_rect(a: &App, o: &Over) -> Rect {
    let p = panel(a);
    match o {
        Over::None => rect(0.0, 0.0, 0.0, 0.0),
        Over::Tools(_) => tools_rect(a),
        Over::Actions(..) => {
            let (w, h, _) = choices_size(a);
            morph::place(a.menu.from, w, h, p.inset(8.0))
        }
        Over::Confirm { ask, .. } => {
            let h = 92.0 + (ask.len() as f32 / 44.0).ceil().clamp(1.0, 3.0) * 22.0;
            rect(p.x + (p.w - ASK) / 2.0, p.y + ((p.h - h) / 2.0).max(8.0), ASK, h)
        }
    }
}

/// Where the open menu came from. The tools' button may have changed its
/// width since, for another name.
pub(super) fn from(a: &App) -> Rect {
    if matches!(a.menu.shade, Over::Tools(_)) { pill(a) } else { a.menu.from }
}

/// A menu on its way out of what was pressed, or back into it.
fn grow(a: &mut App, c: &mut Canvas, to: Rect, inside: impl FnOnce(&mut App, &mut Canvas)) -> Morph {
    let m = Morph::at(from(a), to, Glass::MENU.radius, a.menu.grow.at);
    if a.menu.grow.at <= 0.0 {
        return m;
    }
    c.faded((a.menu.grow.at * 6.0).min(1.0), |c| c.glass(m.shape, &Glass { radius: m.radius, ..Glass::MENU }));
    a.pointer.hits.push((to, Hit::Solid));
    if m.inside > 0.0 {
        c.clipped(m.shape, |c| c.faded(m.inside, |c| inside(a, c)));
    }
    m
}

pub(super) fn menu(a: &mut App, c: &mut Canvas, s: usize) {
    let r = tools_rect(a);
    let m = grow(a, c, r, |a, c| {
        let n = a.world.modes.len() + 2;
        let rows = n.div_ceil(2);
        let w = (r.w - 2.0 * EDGE) / 2.0;
        let icon = pill(a).x + 11.0 - r.x - EDGE;
        for i in 0..n {
            let b = rect(r.x + EDGE + (i / rows) as f32 * w, r.y + EDGE + (i % rows) as f32 * FEATURE, w, FEATURE);
            let (name, glyph, color, key, here) = match i.checked_sub(1).map(|i| a.world.modes.get(i)) {
                Some(None) => ("Settings", Glyph::Gear, Color::rgb(0x9aa4b2), "Ctrl ,".to_string(), false),
                Some(Some(m)) => (m.name, m.glyph, m.color, format!("Ctrl {}", m.key.to_ascii_uppercase()), a.mode == m.mode),
                None => ("Search", Glyph::Search, Color(0xd0f0f2f6), "Everything".to_string(), a.mode == Mode::Home),
            };
            if i == s || (s >= n && here) {
                if i == s { a.skin.mark(c, b.inset(1.0), 10.0, a.kit.accent) } else { c.fill_round(b.inset(1.0), 10.0, HOVER) }
            }
            let y = b.y + b.h / 2.0;
            a.kit.glyphs.draw(c, glyph, b.x + icon, y - 9.0, 18.0, color);
            a.kit.line(c, b.x + icon + 27.0, y, 130.0, name, 14.0, Weight::Medium, TEXT);
            a.kit.right(c, b.right() - 14.0, y, 80.0, &key, 12.0, Weight::Regular, FAINT);
            a.pointer.hits.push((b, Hit::Tool(i)));
        }
    });
    if m.inside < 1.0 && a.menu.grow.at > 0.0 {
        let (name, glyph, color) = face(a);
        let p = pill(a);
        c.clipped(m.shape, |c| c.faded(1.0 - m.inside, |c| pill_face(a, c, p, name, glyph, color)));
    }
}

pub(super) fn choices(a: &mut App, c: &mut Canvas, s: usize, f: &Field) {
    let options = a.options();
    let (_, _, top) = choices_size(a);
    let r = over_rect(a, &a.menu.shade);
    let shown = options.len().min(9);
    let first = (s + 1).saturating_sub(shown);
    grow(a, c, r, |a, c| {
        if top > 10.0 {
            let y = r.y + 24.0;
            if f.text.is_empty() {
                a.kit.line(c, r.x + 18.0, y, 300.0, if a.menu.own { "Search actions" } else { "Search" }, 14.5, Weight::Regular, FAINT);
            }
            let w = a.kit.line(c, r.x + 18.0, y, 300.0, &f.text, 14.5, Weight::Regular, TEXT);
            if a.caret_on() {
                c.fill_rect(rect((r.x + 18.0 + w).round(), y - 9.0, 1.5, 18.0), a.kit.accent.mix(Color::WHITE, 0.35));
            }
            c.fill_rect(rect(r.x + 1.0, r.y + 46.0, r.w - 2.0, 1.0), LINE);
        }
        for (n, i) in options.iter().enumerate().skip(first).take(shown) {
            let b = rect(r.x + 7.0, r.y + top + (n - first) as f32 * 38.0, r.w - 14.0, 38.0);
            if n == s {
                a.skin.mark(c, b.inset(1.0), 9.0, a.kit.accent);
            }
            let act = a.menu.choices[*i].clone();
            let y = b.y + 19.0;
            match &act.icon {
                Some(i) => a.kit.icon(c, i, rect(b.x + 10.0, y - 10.0, 20.0, 20.0)),
                None => a.kit.glyphs.draw(c, act.glyph, b.x + 11.0, y - 9.0, 18.0, Color(0xd0f0f2f6)),
            }
            let end = if act.key.is_empty() { b.right() - 8.0 } else { a.kit.keys(c, b.right() - 8.0, y, act.key, MUTED) };
            a.kit.line(c, b.x + 40.0, y, end - b.x - 46.0, &act.name, 13.8, Weight::Medium, TEXT);
            a.pointer.hits.push((b, Hit::Option(n)));
        }
        if options.is_empty() {
            a.kit.middle(c, rect(r.x, r.y + top - 4.0, r.w, 38.0), "No such action", 13.5, Weight::Regular, FAINT);
        }
    });
}

pub(super) fn confirm(a: &mut App, c: &mut Canvas, p: Rect, ask: &str, yes: &str) {
    c.faded(a.menu.grow.at.clamp(0.0, 1.0), |c| c.fill_exact(p, a.skin.radius, Color(0x66000000)));
    a.pointer.hits.push((p, Hit::Solid));
    let r = over_rect(a, &a.menu.shade);
    let lines = a.kit.fonts.wrap(ask, 16.0, Weight::Medium, 350.0, 3);
    let top = r.y + (r.h - 70.0 - lines.len() as f32 * 22.0) / 2.0 + 4.0;
    grow(a, c, r, |a, c| {
        for (i, l) in lines.iter().enumerate() {
            a.kit.middle(c, rect(r.x + 20.0, top + i as f32 * 22.0, r.w - 40.0, 22.0), l, 16.0, Weight::Medium, TEXT);
        }
        let y = r.bottom() - 52.0;
        let (no, ok) = (rect(r.x + 16.0, y, 174.0, 36.0), rect(r.x + 200.0, y, 174.0, 36.0));
        for (b, t, hit, main) in [(no, "Cancel", Hit::No, false), (ok, yes, Hit::Yes, true)] {
            let hover = a.pointer.at.is_some_and(|m| b.contains(m.0, m.1));
            let red = Color::rgb(0xe5484d);
            c.fill_round(b, 10.0, if main { red.mix(Color::WHITE, if hover { 0.12 } else { 0.0 }) } else if hover { Color(0x2cffffff) } else { Color(0x1cffffff) });
            a.kit.middle(c, b, t, 14.0, Weight::Medium, TEXT);
            a.pointer.hits.push((b, hit));
        }
    });
}

pub(super) fn toast(a: &mut App, c: &mut Canvas, p: Rect) {
    // What is being waited for stays until it comes.
    let (t, k) = match (&a.say, &a.waits) {
        (Some((t, since)), _) => {
            let e = since.elapsed().as_secs_f32();
            (t.clone(), (e / 0.12).min(1.0).min(((1.9 - e) / 0.25).clamp(0.0, 1.0)))
        }
        (None, Some(t)) => (t.clone(), 1.0),
        _ => return,
    };
    let lines = a.kit.fonts.wrap(&t, 14.0, Weight::Medium, 560.0, 3);
    let w = lines.iter().map(|l| a.kit.fonts.width(l, 14.0, Weight::Medium)).fold(0.0, f32::max) + 40.0;
    let h = lines.len() as f32 * 20.0 + 16.0;
    let r = rect(p.x + (p.w - w) / 2.0, p.bottom() - 18.0 - h, w, h);
    c.faded(k, |c| {
        c.glass(r, &Glass { radius: h.min(36.0) / 2.0, ..Glass::PILL });
        c.fill_round(r, h.min(36.0) / 2.0, Color(0x50101216));
        for (i, l) in lines.iter().enumerate() {
            a.kit.middle(c, rect(r.x + 14.0, r.y + 8.0 + i as f32 * 20.0, w - 28.0, 20.0), l, 14.0, Weight::Medium, TEXT);
        }
    });
}
