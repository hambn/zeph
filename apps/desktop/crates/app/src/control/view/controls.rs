//! What stands at the right of a row: switches, choices, buttons, keys.

use super::{RED, over, turn};
use super::below::{ANYWHERE, INSIDE};
use crate::control::{Anywhere, Button, Control, ControlApp, Do, Hit, INSET, Menu, Row, TYPE};
use crate::prefs::{self, Kind};
use crate::ui::field::Field;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, MUTED, TEXT};
use host::keys::{self as shortcuts, Code};
use paint::canvas::{Canvas, Color, Rect, rect};
use paint::text::{Weight, style};

pub(super) const TEXT_FIELD: f32 = 236.0;

pub(super) const LISTEN: f32 = 168.0;

/// The small arrow after the name of what is not as it came.
pub(super) fn undo(a: &mut ControlApp, c: &mut Canvas, x: f32, y: f32, back: Do, view: Rect) {
    let r = rect(x + 5.0, y - 11.0, 22.0, 22.0);
    let hover = over(a, r, view);
    if hover {
        c.fill_round(r, 7.0, Color(0x20ffffff));
    }
    a.kit.glyphs.center(c, Glyph::Undo, r, 14.5, if hover { TEXT } else { a.kit.accent.mix(Color::WHITE, 0.4) });
    a.hits.push((r, view, Hit::Do(back)));
}

pub(super) fn switch(a: &mut ControlApp, c: &mut Canvas, x: f32, y: f32, on: bool, hit: Hit, view: Rect) {
    let r = rect(x, y - 12.0, 42.0, 24.0);
    let k = turn(a, &format!("{hit:?}"), on as u8 as f32).clamp(0.0, 1.0);
    let hover = over(a, r, view);
    c.fill_round(r, 12.0, Color(if hover { 0x3cffffff } else { 0x2affffff }).mix(a.kit.accent.mix(Color::WHITE, if hover { 0.1 } else { 0.0 }), k));
    let knob = rect(r.x + 3.0 + k * 18.0, r.y + 3.0, 18.0, 18.0);
    c.fill_exact(knob, a.skin.look.corner(12.0, 42.0, 24.0).min(9.0), Color::WHITE);
    a.hits.push((r, view, hit));
}

/// One line of text that can be edited.
pub(super) fn write(a: &mut ControlApp, c: &mut Canvas, r: Rect, f: &Field, on: bool, hint: &str, hint_color: Color) {
    const SIZE: f32 = TYPE;
    let y = r.y + r.h / 2.0;
    if f.text.is_empty() {
        a.kit.line(c, r.x, y, r.w, hint, SIZE, Weight::Regular, hint_color);
    }
    if !on {
        a.kit.line(c, r.x, y, r.w, &f.text, SIZE, Weight::Regular, TEXT);
        return;
    }
    let mut to = |t: &str| a.kit.fonts.width(t, SIZE, Weight::Regular);
    let (at, start, end) = (to(&f.text[..f.at]), to(&f.text[..f.range().start]), to(&f.text[..f.range().end]));
    // The text only moves when the caret would leave the field.
    let most = (to(&f.text) - r.w + 3.0).max(0.0);
    a.slid = a.slid.min(at).max(at - r.w + 3.0).min(most).max(0.0);
    let x = r.x - a.slid;
    let base = y + a.kit.fonts.cap(SIZE, Weight::Regular) / 2.0;
    c.clipped(rect(r.x - 1.0, r.y, r.w + 2.0, r.h), |c| {
        if end > start {
            c.fill_round(rect(x + start, y - 9.0, end - start, 18.0), 3.0, a.kit.accent.fade(0.55));
        }
        a.kit.fonts.draw(c, x, base, &f.text, style(SIZE, Weight::Regular, TEXT));
        if a.caret_on() {
            c.fill_rect(rect((x + at).round(), y - 9.0, 1.5, 18.0), a.kit.accent.mix(Color::WHITE, 0.35));
        }
    });
}

/// What to show while the keys for this action are chosen.
pub(super) fn listening(a: &ControlApp, id: &str) -> Option<String> {
    let h = a.record.as_ref().filter(|r| r.id == id)?.held;
    let held: Vec<&str> = [(h.logo, shortcuts::LOGO), (h.ctrl, "Ctrl"), (h.alt, "Alt"), (h.shift, "Shift")].iter().filter(|m| m.0).map(|m| m.1).collect();
    Some(if held.is_empty() { "Press the keys…".into() } else { held.join(" + ") + " + …" })
}

pub(super) fn keys_width(a: &mut ControlApp, keys: &str) -> f32 {
    keys.split('+').map(|k| (a.kit.fonts.width(k, 11.5, Weight::Medium) + 11.0).max(20.0) + 4.0).sum()
}

pub(super) fn button_width(a: &mut ControlApp, b: &Button) -> f32 {
    if b.glyph.is_some() { 28.0 } else { a.kit.fonts.width(&b.name, 13.0, Weight::Medium) + 26.0 }
}

/// A few short choices stand side by side; more of them open as a menu.
pub(super) fn segments(a: &mut ControlApp, p: &prefs::Pref) -> Option<Vec<f32>> {
    if p.key=="speech.source" && cfg!(windows){return None;}
    let Kind::Choice(all) = p.kind else { return None };
    let v: Vec<f32> = all.iter().map(|t| a.kit.fonts.width(t, 13.0, Weight::Medium) + 24.0).collect();
    (all.len() <= 4 && v.iter().sum::<f32>() < 390.0).then_some(v)
}

pub(super) fn button(a: &mut ControlApp, c: &mut Canvas, r: Rect, b: &Button, view: Rect) {
    let hover = over(a, r, view);
    let color = if b.red { RED.mix(Color::WHITE, 0.35) } else { TEXT };
    match b.glyph {
        Some(g) => {
            if hover {
                c.fill_round(r, 8.0, Color(0x20ffffff));
            }
            a.kit.glyphs.center(c, g, r, 16.0, if hover { TEXT } else { MUTED });
        }
        None => {
            c.fill_round(r, 8.0, if b.red { RED.fade(if hover { 0.34 } else { 0.22 }) } else { Color(if hover { 0x2effffff } else { 0x1cffffff }) });
            a.kit.middle(c, r, &b.name, 13.0, Weight::Medium, color);
        }
    }
    a.hits.push((r, view, Hit::Do(b.act.clone())));
}

/// What changes the setting. Gives where it begins.
pub(super) fn control(a: &mut ControlApp, c: &mut Canvas, r: &Row, right: f32, y: f32, view: Rect) -> f32 {
    match &r.control {
        Control::None => right,
        Control::Switch(k) => {
            let on = a.on(k);
            switch(a, c, right - 42.0, y, on, Hit::Switch(k.clone()), view);
            right - 42.0
        }
        Control::Turn(d, on) => {
            switch(a, c, right - 42.0, y, *on, Hit::Do(d.clone()), view);
            right - 42.0
        }
        Control::Value(t) => {
            let w = a.kit.fonts.width(t, 14.0, Weight::Medium);
            a.kit.line(c, right - w, y, w + 4.0, t, 14.0, Weight::Medium, TEXT);
            right - w
        }
        Control::Keys(k) => a.kit.keys(c, right, y, k, MUTED),
        Control::Key(id, k) => match (listening(a, id), k) {
            (Some(t), _) => {
                let r = rect(right - LISTEN, y - 15.0, LISTEN, 30.0);
                c.fill_round(r, 8.0, a.kit.accent.fade(0.2));
                c.stroke_round(r, 8.0, 1.5, a.kit.accent);
                a.kit.middle(c, r, &t, 13.0, Weight::Medium, TEXT);
                r.x
            }
            (None, Some(k)) => a.kit.keys(c, right, y, &shortcuts::name(*k), TEXT),
            _ => right,
        },
        Control::Heads(far) => {
            let left = right - INSIDE - if *far { ANYWHERE } else { 0.0 };
            a.kit.line(c, left, y, INSIDE, "In Zeph", 12.5, Weight::Medium, MUTED);
            if *far {
                a.kit.line(c, left + INSIDE, y, ANYWHERE, "From anywhere", 12.5, Weight::Medium, MUTED);
            }
            left
        }
        Control::Both(inside, any) => {
            let left = right - INSIDE - if matches!(any, Anywhere::Not) { 0.0 } else { ANYWHERE };
            let end = left + keys_width(a, inside) - 4.0;
            a.kit.keys(c, end, y, inside, TEXT);
            let cell = rect(left + INSIDE, y - 14.0, ANYWHERE, 28.0);
            match any {
                Anywhere::Not => {}
                Anywhere::Line(line) => {
                    let copy = Button { name: "Copy".into(), glyph: None, act: Do::Copy(line.clone()), red: false };
                    let w = button_width(a, &copy);
                    button(a, c, rect(cell.x, cell.y, w, cell.h), &copy, view);
                }
                Anywhere::Key(id, key) => key_cell(a, c, cell, id, *key, view),
            }
            left
        }
        Control::Text(id, hint) => {
            let r = rect(right - TEXT_FIELD, y - 15.0, TEXT_FIELD, 30.0);
            let on = a.typing.as_deref() == Some(id);
            c.fill_round(r, 8.0, Color(if on || over(a, r, view) { 0x3a000000 } else { 0x2a000000 }));
            c.stroke_round(r, 8.0, 1.0, if on { a.kit.accent } else { Color(0x20ffffff) });
            let mut f = a.field.clone();
            if !on {
                f.set(&a.text_of(id));
            }
            write(a, c, rect(r.x + INSET.1, r.y, r.w - INSET.1 * 2.0, r.h), &f, on, hint, FAINT);
            a.hits.push((r, view, Hit::Text(id.clone())));
            r.x
        }
        Control::Pick(p) => {
            let now = prefs::get(&a.set, p.key).to_string();
            let Some(widths) = segments(a, p) else {
                let w = a.kit.fonts.width(&now, 13.5, Weight::Medium) + 42.0;
                let r = rect(right - w, y - 15.0, w, 30.0);
                // The button is the menu while that is open.
                let k = if matches!(&a.shade, Some(Menu::Pick(o, _)) if o.key == p.key) { 1.0 - a.grow.at.clamp(0.0, 1.0) } else { 1.0 };
                let hover = over(a, r, view);
                c.faded(k, |c| {
                    c.fill_round(r, 8.0, Color(if hover { 0x2effffff } else { 0x1cffffff }));
                    a.kit.line(c, r.x + 13.0, y, w, &now, 13.5, Weight::Medium, TEXT);
                    a.kit.glyphs.draw(c, Glyph::Down, r.right() - 23.0, y - 5.5, 12.0, MUTED);
                });
                a.hits.push((r, view, Hit::Pick(p.key)));
                return r.x;
            };
            let Kind::Choice(all) = p.kind else { return right };
            let total: f32 = widths.iter().sum::<f32>() + 4.0;
            let plate = rect(right - total, y - 15.0, total, 30.0);
            c.fill_round(plate, 9.0, Color(0x2a000000));
            c.stroke_round(plate, 9.0, 1.0, Color(0x18ffffff));
            let at = all.iter().position(|v| *v == now).unwrap_or(0) as f32;
            let at = turn(a, p.key, at).clamp(0.0, all.len() as f32 - 1.0);
            let edge = |i: usize| plate.x + 2.0 + widths[..i].iter().sum::<f32>();
            let (i, k) = (at as usize, at.fract());
            let j = (i + 1).min(all.len() - 1);
            let mix = |a: f32, b: f32| a + (b - a) * k;
            c.fill_round(rect(mix(edge(i), edge(j)), plate.y + 2.0, mix(widths[i], widths[j]), 26.0), 7.5, Color(0x30ffffff));
            for (i, t) in all.iter().enumerate() {
                let s = rect(edge(i), plate.y + 2.0, widths[i], 26.0);
                let chosen = *t == now;
                a.kit.middle(c, s, t, 13.0, Weight::Medium, if chosen || over(a, s, view) { TEXT } else { MUTED });
                a.hits.push((s, view, Hit::Set(p.key, t.to_string())));
            }
            plate.x
        }
    }
}

/// A key that is changed by clicking it.
fn key_cell(a: &mut ControlApp, c: &mut Canvas, r: Rect, id: &str, key: Option<Code>, view: Rect) {
    let hover = over(a, r, view);
    a.hits.push((r, view, Hit::Do(Do::Record(id.into()))));
    if let Some(t) = listening(a, id) {
        c.fill_round(r, 8.0, a.kit.accent.fade(0.2));
        c.stroke_round(r, 8.0, 1.5, a.kit.accent);
        a.kit.middle(c, r, &t, 13.0, Weight::Medium, TEXT);
        return;
    }
    c.fill_round(r, 8.0, Color(if hover { 0x22ffffff } else { 0x0cffffff }));
    c.stroke_round(r, 8.0, 1.0, Color(if hover { 0x30ffffff } else { 0x14ffffff }));
    match key {
        Some(k) => {
            let name = shortcuts::name(k);
            let end = r.x + 8.0 + keys_width(a, &name) - 4.0;
            a.kit.keys(c, end, r.y + r.h / 2.0, &name, TEXT);
        }
        None => {
            a.kit.line(c, r.x + 10.0, r.y + r.h / 2.0, r.w - 20.0, if hover { "Set a key" } else { "None" }, 12.5, Weight::Regular, if hover { TEXT } else { FAINT });
        }
    }
}
