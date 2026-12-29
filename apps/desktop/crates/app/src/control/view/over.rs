//! What floats above: lists to choose from, questions, short messages.

use super::{NAV, RED, round, split};
use crate::control::{CMDS, ControlApp, Hit, MENU_ROWS};
use crate::prefs;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, TEXT, scroll_bar};
use crate::ui::morph::{self, Morph};
use paint::canvas::{Canvas, Color, Rect, rect};
use paint::glass::Glass;
use paint::text::Weight;

fn grown(a: &mut ControlApp, c: &mut Canvas, to: Rect, inside: impl FnOnce(&mut ControlApp, &mut Canvas)) {
    let k = a.grow.at.clamp(0.0, 1.0);
    if k <= 0.0 {
        return;
    }
    let m = Morph::at(a.from, to, Glass::MENU.radius, k);
    c.faded((k * 6.0).min(1.0), |c| c.glass(m.shape, &Glass { radius: m.radius, ..Glass::MENU }));
    if m.inside > 0.0 {
        c.clipped(m.shape, |c| c.faded(m.inside, |c| inside(a, c)));
    }
}

pub(super) fn options(a: &mut ControlApp, c: &mut Canvas, p: &'static prefs::Pref, s: usize) {
    let all = prefs::choices(p);
    let shown = all.len().min(MENU_ROWS);
    let w = all.iter().map(|t| a.kit.fonts.width(t, 13.8, Weight::Medium)).fold(0.0, f32::max) + 62.0;
    let panel = a.panel;
    let r = morph::place(a.from, w.max(a.from.w), shown as f32 * 34.0 + 12.0, panel.inset(8.0));
    a.hits.push((panel, panel, Hit::Away));
    a.hits.push((r, panel, Hit::Solid));
    let now = prefs::get(&a.set, p.key).to_string();
    grown(a, c, r, |a, c| {
        for (n, (i, t)) in all.iter().enumerate().skip(a.first).take(shown).enumerate() {
            let b = rect(r.x + 6.0, r.y + 6.0 + n as f32 * 34.0, r.w - 12.0, 34.0);
            if i == s {
                a.skin.mark(c, b.inset(1.0), 9.0, a.kit.accent);
            }
            if *t == now {
                a.kit.glyphs.draw(c, Glyph::Check, b.x + 9.0, b.y + 9.5, 15.0, TEXT);
            }
            a.kit.line(c, b.x + 32.0, b.y + 17.0, w, t, 13.8, Weight::Medium, TEXT);
            a.hits.push((b, panel, Hit::Option(i)));
        }
        scroll_bar(c, r.right() - 7.0, rect(r.x, r.y + 4.0, r.w, r.h - 8.0), a.first as f32 * 34.0, all.len() as f32 * 34.0 + 4.0, 1.0);
    });
}

/// What can be done with the text, where the pointer is.
pub(super) fn edits(a: &mut ControlApp, c: &mut Canvas, s: usize) {
    let panel = a.panel;
    let r = morph::place(a.from, 196.0, CMDS.len() as f32 * 32.0 + 12.0, panel.inset(8.0));
    a.hits.push((panel, panel, Hit::Away));
    a.hits.push((r, panel, Hit::Solid));
    grown(a, c, r, |a, c| {
        for (i, (cmd, name, key)) in CMDS.into_iter().enumerate() {
            let b = rect(r.x + 6.0, r.y + 6.0 + i as f32 * 32.0, r.w - 12.0, 32.0);
            let can = a.can(cmd);
            if i == s && can {
                a.skin.mark(c, b.inset(1.0), 9.0, a.kit.accent);
            }
            a.kit.line(c, b.x + 12.0, b.y + 16.0, 110.0, name, 13.8, Weight::Medium, if can { TEXT } else { FAINT });
            let w = a.kit.fonts.width(key, 12.0, Weight::Regular);
            a.kit.line(c, b.right() - 10.0 - w, b.y + 16.0, w + 4.0, key, 12.0, Weight::Regular, if i == s && can { TEXT } else { FAINT });
            if can {
                a.hits.push((b, panel, Hit::Clip(cmd)));
            }
        }
    });
}

/// A question; what cannot be taken back lightly has a red answer.
pub(super) fn ask(a: &mut ControlApp, c: &mut Canvas, text: &str, yes: &str, red: bool) {
    let (panel, round) = (a.panel, round(a));
    c.faded(a.grow.at.clamp(0.0, 1.0), |c| c.fill_exact(panel, round, Color(0x66000000)));
    a.hits.push((panel, panel, Hit::Solid));
    let lines = a.kit.fonts.wrap(text, 16.0, Weight::Medium, 340.0, 4);
    let h = 100.0 + lines.len() as f32 * 22.0;
    let r = rect(panel.x + (panel.w - 390.0) / 2.0, panel.y + (panel.h - h) / 2.0, 390.0, h);
    grown(a, c, r, |a, c| {
        for (i, l) in lines.iter().enumerate() {
            a.kit.middle(c, rect(r.x + 20.0, r.y + 24.0 + i as f32 * 22.0, r.w - 40.0, 22.0), l, 16.0, Weight::Medium, TEXT);
        }
        let y = r.bottom() - 52.0;
        for (b, t, hit, main) in [(rect(r.x + 16.0, y, 174.0, 36.0), "Cancel", Hit::No, false), (rect(r.x + 200.0, y, 174.0, 36.0), yes, Hit::Yes, true)] {
            let hover = a.mouse.is_some_and(|m| b.contains(m.0, m.1));
            c.fill_round(b, 10.0, if main { (if red { RED } else { a.kit.accent }).mix(Color::WHITE, if hover { 0.12 } else { 0.0 }) } else { Color(if hover { 0x2cffffff } else { 0x1cffffff }) });
            a.kit.middle(c, b, t, 14.0, Weight::Medium, if main { Color::WHITE } else { TEXT });
            if main == a.answer {
                c.stroke_round(b.inset(-3.0), 12.0, 2.0, a.kit.accent.mix(Color::WHITE, 0.25));
            }
            a.hits.push((b, panel, hit));
        }
    });
}

pub(super) fn toast(a: &mut ControlApp, c: &mut Canvas) {
    let (t, k) = match (&a.say, a.busy) {
        (Some((t, since)), _) => {
            let e = since.elapsed().as_secs_f32();
            (t.clone(), (e / 0.12).min(1.0).min(((2.6 - e) / 0.25).clamp(0.0, 1.0)))
        }
        (None, Some(t)) => (t.to_string(), 1.0),
        _ => return,
    };
    let w = a.kit.fonts.width(&t, 13.8, Weight::Medium).min(560.0) + 40.0;
    let r = rect(split(a) + (a.panel.w - NAV - w) / 2.0, a.panel.bottom() - 54.0, w, 36.0);
    c.faded(k, |c| {
        c.glass(r, &Glass::PILL);
        c.fill_round(r, 18.0, Color(0x50101216));
        a.kit.middle(c, r, &t, 13.8, Weight::Medium, TEXT);
    });
}
