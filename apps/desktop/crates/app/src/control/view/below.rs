//! What stands under a row: pictures to choose from, words, charts.

use super::{over, turn};
use super::page::{card, cell, flow};
use crate::control::{Below, ControlApp, Hit, Row, watch};
use crate::prefs;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, LINE, MUTED, TEXT};
use crate::ui::skin::{self, Skin};
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::text::Weight;

/// The small pictures of styles and themes: how many beside each other.
pub(super) const CARDS: usize = 6;
pub(super) const CARD_H: f32 = 74.0;
pub(super) const THEME_H: f32 = 50.0;
/// The small picture of a screen.
pub(super) const SCREEN: (f32, f32) = (208.0, 122.0);

pub(super) const CHART: f32 = 46.0;
/// The two columns of keys.
pub(super) const INSIDE: f32 = 104.0;
pub(super) const ANYWHERE: f32 = 176.0;
/// A line of the list of names and keys.
pub(super) const GRID: f32 = 34.0;

pub(super) fn below(a: &mut ControlApp, c: &mut Canvas, r: &Row, b: Rect, view: Rect) {
    match &r.below {
        Below::None => {}
        Below::Layouts => {
            let now = prefs::get(&a.set, "home.layout").to_string();
            for (i, name) in prefs::pref("home.layout").map(prefs::choices).unwrap_or_default().iter().enumerate() {
                let t = card(b, i, CARD_H);
                layout(a, c, t, name);
                named(a, c, t, name, *name == now, view, "home.layout");
            }
        }
        Below::Styles => {
            let now = prefs::get(&a.set, "look.style").to_string();
            let theme = prefs::get(&a.set, "look.theme").to_string();
            for (i, name) in skin::STYLES.iter().enumerate() {
                let t = card(b, i, CARD_H);
                example(a, c, t, &Skin::with(&a.set, true, name, &theme), 11.0);
                named(a, c, t, name, *name == now, view, "look.style");
            }
        }
        Below::Themes => {
            let now = prefs::get(&a.set, "look.theme").to_string();
            let style = prefs::get(&a.set, "look.style").to_string();
            for (i, name) in skin::THEME_NAMES.iter().enumerate() {
                let t = card(b, i, THEME_H);
                if t.bottom() + 26.0 > view.y && t.y < view.bottom() {
                    example(a, c, t, &Skin::with(&a.set, true, &style, name), 8.0);
                }
                named(a, c, t, name, *name == now, view, "look.theme");
            }
        }
        Below::Accents => {
            let now = prefs::get(&a.set, "look.accent").to_string();
            let w = b.w / CARDS as f32;
            for (i, name) in prefs::ACCENTS.iter().enumerate() {
                let color = if *name == "Your own" { skin::own(prefs::get(&a.set, "look.own")).unwrap_or(Color::rgb(0x59606c)) } else { prefs::accent(name).unwrap_or_else(skin::desktop_accent) };
                let on = *name == now;
                let r = rect(b.x + (i % CARDS) as f32 * w, b.y + (i / CARDS) as f32 * 30.0, w - 6.0, 26.0);
                let hover = over(a, r, view);
                if on || hover {
                    c.fill_round(r, 13.0, Color(if on { 0x22ffffff } else { 0x12ffffff }));
                }
                let dot = rect(r.x + 5.0, r.y + 5.0, 16.0, 16.0);
                c.fill_round(dot, 8.0, color);
                if on {
                    a.kit.glyphs.center(c, Glyph::Check, dot, 12.0, Color::WHITE);
                }
                a.kit.line(c, r.x + 28.0, r.y + 13.0, w - 34.0, name, 12.5, Weight::Medium, if on { TEXT } else { MUTED });
                a.hits.push((r, view, Hit::Set("look.accent", name.to_string())));
            }
        }
        Below::Places => {
            let now = prefs::get(&a.set, "window.place").to_string();
            let s = rect(b.x, b.y, SCREEN.0, SCREEN.1);
            c.fill_round(s, 10.0, Fill::Across(Color::rgb(0x33507f), Color::rgb(0x6d4468)));
            c.stroke_round(s, 10.0, 1.0, Color(0x30ffffff));
            let (w, h) = (s.w / 3.0, s.h / 3.0);
            let small = (52.0, 32.0);
            for (i, name) in skin::PLACES.iter().enumerate().take(9) {
                let cell = rect(s.x + (i % 3) as f32 * w, s.y + (i / 3) as f32 * h, w, h);
                let r = rect(cell.x + (w - small.0) / 2.0, cell.y + (h - small.1) / 2.0, small.0, small.1);
                if over(a, cell, view) && *name != now {
                    c.fill_round(r, 5.0, Color(0x2cffffff));
                }
                c.stroke_round(r, 5.0, 1.0, Color(0x3cffffff));
                a.hits.push((cell, view, Hit::Set("window.place", name.to_string())));
            }
            // The window itself glides to where it was put.
            let p = a.skin.place;
            let to = (p.x as f32 * w, if p.y == 2 { -0.35 * h } else { p.y as f32 * h });
            let (dx, dy) = (turn(a, "place.x", to.0 / 100.0) * 100.0, turn(a, "place.y", to.1 / 100.0) * 100.0);
            c.fill_round(rect(s.x + s.w / 2.0 + dx - small.0 / 2.0, s.y + s.h / 2.0 + dy - small.1 / 2.0, small.0, small.1), 5.0, a.kit.accent.mix(Color::WHITE, 0.1));
            let names: Vec<String> = skin::PLACES.iter().map(|p| p.to_string()).collect();
            let left = s.right() + 20.0;
            for (n, q) in names.iter().zip(flow(a, &names, b.right() - left).0) {
                let r = rect(left + q.x, b.y + q.y + 4.0, q.w, q.h);
                chip(a, c, r, n, *n == now, view, Hit::Set("window.place", n.clone()));
            }
        }
        Below::Many(key, names) => {
            let (spots, _) = flow(a, names, b.w);
            for (n, s) in names.iter().zip(spots) {
                let r = rect(b.x + s.x, b.y + s.y, s.w, s.h);
                if r.bottom() < view.y || r.y > view.bottom() {
                    a.hits.push((r, view, Hit::Part(key, n.clone())));
                    continue;
                }
                let on = !prefs::off(&a.set, key, n);
                chip(a, c, r, n, on, view, Hit::Part(key, n.clone()));
            }
        }
        Below::Bar(k, color) => {
            let left = b.x + if r.icon.is_some() { 38.0 } else { 0.0 };
            let w = b.right() - left;
            // Below a round end nothing can be told apart.
            let k = turn(a, &format!("bar {}", r.title), *k).clamp(0.0, 1.0);
            c.fill_round(rect(left, b.y - 2.0, w, 5.0), 2.5, Color(0x14ffffff));
            c.fill_round(rect(left, b.y - 2.0, (w * k).max(5.0), 5.0), 2.5, *color);
        }
        Below::Chart(v, least, color) => {
            let left = b.x + if r.icon.is_some() { 38.0 } else { 0.0 };
            let s = rect(left, b.y, b.right() - left, CHART);
            c.fill_round(s, 7.0, Color(0x18000000));
            let top = v.iter().fold(*least, |m, x| m.max(*x)) * 1.15;
            let step = s.w / (watch::SEEN - 1) as f32;
            let from = s.right() - (v.len().max(1) - 1) as f32 * step;
            c.clipped(s, |c| {
                for (i, x) in v.iter().enumerate() {
                    let h = (s.h * x / top).max(1.5);
                    c.fill_round(rect(from + i as f32 * step - step + 1.5, s.bottom() - h, step - 1.5, h), 1.5, color.fade(if i + 1 == v.len() { 1.0 } else { 0.55 }));
                }
            });
        }
        Below::Parts(v) => {
            let left = b.x + if r.icon.is_some() { 38.0 } else { 0.0 };
            let w = b.right() - left;
            let all = v.iter().map(|p| p.1).sum::<u64>().max(1) as f32;
            let bar = rect(left, b.y, w, 12.0);
            let mut x = 0.0;
            for (i, (_, n, color)) in v.iter().enumerate() {
                let wide = w * *n as f32 / all;
                let last = i + 1 == v.len();
                // Cut out of one bar with round ends, with a small gap between.
                c.clipped(rect(bar.x + x, bar.y, (wide - if last { 0.0 } else { 1.5 }).max(1.0), bar.h), |c| c.fill_round(bar, 4.0, *color));
                x += wide;
            }
            for (i, (t, n, color)) in v.iter().enumerate() {
                let (x, y) = (left + (i % 3) as f32 * w / 3.0, b.y + 30.0 + (i / 3) as f32 * 22.0);
                c.fill_round(rect(x, y - 4.0, 8.0, 8.0), 4.0, *color);
                let t = a.kit.line(c, x + 15.0, y, w / 3.0 - 75.0, t, 12.5, Weight::Regular, TEXT);
                a.kit.line(c, x + 15.0 + t + 7.0, y, 70.0, &engine::files::size(*n), 12.5, Weight::Regular, FAINT);
            }
        }
        Below::Grid(v) => {
            for (i, (name, keys)) in v.iter().enumerate() {
                let Rect { x, y: top, w, .. } = cell(b, v.len(), i);
                if i % v.len().div_ceil(2) > 0 {
                    c.fill_rect(rect(x, top, w, 1.0), LINE);
                }
                let y = top + GRID / 2.0;
                let left = a.kit.keys(c, x + w, y, keys, TEXT);
                a.kit.line(c, x, y, left - x - 4.0, name, 13.5, Weight::Regular, TEXT);
            }
        }
        Below::Lines(v) => {
            for (i, t) in v.iter().enumerate() {
                let y = b.y + 8.0 + i as f32 * 20.0;
                c.fill_round(rect(b.x + 44.0, y - 2.0, 4.0, 4.0), 2.0, FAINT);
                a.kit.line(c, b.x + 56.0, y, b.w - 60.0, t, 13.0, Weight::Regular, MUTED);
            }
        }
    }
}

/// A name in a pill that is on or off.
fn chip(a: &mut ControlApp, c: &mut Canvas, r: Rect, name: &str, on: bool, view: Rect, hit: Hit) {
    let hover = over(a, r, view);
    c.fill_round(r, 13.0, if on { a.kit.accent.fade(if hover { 0.5 } else { 0.34 }) } else { Color(if hover { 0x1cffffff } else { 0x0affffff }) });
    c.stroke_round(r, 13.0, 1.0, Color(if on { 0x22ffffff } else { 0x12ffffff }));
    a.kit.middle(c, r, name, 12.5, Weight::Medium, if on { TEXT } else { FAINT });
    a.hits.push((r, view, hit));
}

/// A small first page: its field, the lines of the list and the panel with the
/// suggestions.
fn layout(a: &mut ControlApp, c: &mut Canvas, t: Rect, name: &str) {
    let (line, panel, icon) = (Color(0x50ffffff), Color(0x1cffffff), a.kit.accent.mix(Color::WHITE, 0.25));
    c.fill_round(t, 9.0, Color(0x24000000));
    c.stroke_round(t, 9.0, 1.0, Color(0x1cffffff));
    let (x, w) = (t.x + 9.0, t.w - 18.0);
    let half = (w - 7.0) / 2.0;
    c.fill_exact(rect(x, t.y + 9.0, w * 0.5, 4.0), 2.0, line);
    let top = t.y + 20.0;
    let room = t.bottom() - 9.0 - top;
    let mut lines = |x: f32, y: f32, n: usize| (0..n).for_each(|i| c.fill_exact(rect(x, y + i as f32 * 9.0, half * [0.95, 0.7, 0.85, 0.6, 0.8][i % 5], 3.5), 1.7, line));
    let side = match name {
        "Side by side" => {
            lines(x, top + 1.0, 5);
            rect(x + half + 7.0, top, half, room)
        }
        "Mirrored" => {
            lines(x + half + 7.0, top + 1.0, 5);
            rect(x, top, half, room)
        }
        "Stacked" => {
            lines(x, top + 28.0, 2);
            lines(x + half + 7.0, top + 28.0, 2);
            rect(x, top, w, 21.0)
        }
        _ => return,
    };
    c.fill_round(side, 4.0, panel);
    let across = (side.w / 13.0) as usize;
    let gap = (side.w - across as f32 * 7.0) / (across + 1) as f32;
    for i in 0..across * if side.h > 30.0 { 2 } else { 1 } {
        c.fill_exact(rect(side.x + gap + (i % across) as f32 * (7.0 + gap), side.y + 7.0 + (i / across) as f32 * 13.0, 7.0, 7.0), 2.0, icon);
    }
}

/// A small desktop with a small window on it, in another look.
fn example(a: &mut ControlApp, c: &mut Canvas, t: Rect, k: &Skin, side: f32) {
    let accent = a.kit.accent;
    c.fill_round(t, 9.0, Fill::Across(Color::rgb(0x4a7bd8), Color::rgb(0xb0578f)));
    c.fill_exact(rect(t.x + t.w * 0.58, t.y + t.h * 0.1, t.h * 0.55, t.h * 0.55), t.h, Color::rgb(0xf2b36b).fade(0.75));
    let p = rect(t.x + side + 4.0, t.y + side, t.w - side * 2.0 - 8.0, t.h - side * 2.0);
    let round = (k.radius * 0.42).min(p.h / 2.0);
    k.body(c, p, round, (9.0, 3.0));
    k.edge(c, p, round, accent, 0.4);
    let ink = |n: f32| if k.look.light { Color(0xff17191d).fade(n) } else { Color::rgb(0xfdfeff).fade(n) };
    c.fill_exact(rect(p.x + 9.0, p.y + 8.0, 5.0, 5.0), 2.5, accent);
    let mut y = 8.5;
    for w in [0.5, 0.74, 0.6, 0.7] {
        if y + 9.0 > p.h {
            break;
        }
        c.fill_exact(rect(p.x + 18.0, p.y + y, (p.w - 28.0) * w, 3.5), 1.7, ink(0.45));
        y += 9.5;
    }
}

fn named(a: &mut ControlApp, c: &mut Canvas, t: Rect, name: &str, on: bool, view: Rect, key: &'static str) {
    if on || over(a, t, view) {
        c.stroke_round(t.inset(-3.0), 12.0, 2.0, if on { a.kit.accent } else { Color(0x40ffffff) });
    }
    a.kit.middle(c, rect(t.x - 4.0, t.bottom() + 5.0, t.w + 8.0, 20.0), name, 12.5, Weight::Medium, if on { TEXT } else { MUTED });
    a.hits.push((t, view, Hit::Set(key, name.to_string())));
}
