//! The wide card of a text in two languages.

use super::acts::TranslateAct;
use crate::features::translate;
use crate::item::{Act, Action, action};
use crate::launcher::App;
use crate::launcher::hero::{card, half, room, seam};
use crate::ui::art::does;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, MUTED, TEXT};
use engine::net::language_name;
use paint::canvas::{Canvas, Color, Fill, rect};
use paint::text::Weight;

/// Whether a text runs from right to left.
fn leftward(t: &str) -> bool {
    t.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff))
}

/// A text as large as fits, and further down when it still does not.
fn passage(a: &mut App, c: &mut Canvas, i: usize, text: &str, color: Color) {
    let h = half(i);
    let r = rect(h.x + 22.0, h.y + 16.0, h.w - 48.0, h.h - 66.0);
    let mut lines = Vec::new();
    let mut size = 23.0;
    for s in [23.0, 19.0, 16.0, 14.5] {
        size = s;
        lines = text.lines().flat_map(|l| a.kit.fonts.wrap(l, s, Weight::Medium, r.w, 400)).collect();
        if lines.len() as f32 * s * 1.4 <= r.h {
            break;
        }
    }
    let step = size * 1.4;
    let total = lines.len() as f32 * step;
    let most = (total - r.h).max(0.0);
    a.features.translate.read[i] = a.features.translate.read[i].min(most);
    let at = a.features.translate.read[i];
    let back = leftward(text);
    c.scrolled(r, at.min(14.0), (most - at).min(14.0), |c| {
        for (n, l) in lines.iter().enumerate() {
            let y = r.y - at + (n as f32 + 0.5) * step;
            if y < r.y - step || y > r.bottom() + step {
                continue;
            }
            if back {
                // With the mark, a line that begins with a name in Latin letters stays in order.
                a.kit.right(c, r.right(), y, r.w + 4.0, &format!("\u{200f}{l}"), size, Weight::Medium, color);
            } else {
                a.kit.line(c, r.x, y, r.w + 4.0, l, size, Weight::Medium, color);
            }
        }
    });
}

/// The wheel over a long text moves it.
pub fn wheel(a: &mut App, x: f32, y: f32, dy: f32) -> bool {
    if room(a) == 0.0 || !card().contains(x, y) {
        return false;
    }
    let i = (x > half(1).x) as usize;
    a.features.translate.read[i] = (a.features.translate.read[i] + dy).max(0.0);
    a.dirty = true;
    true
}

pub(crate) fn draw(a: &mut App, c: &mut Canvas, from: Option<&'static str>, to: &'static str, text: &str) {
    let real = translate::source(from, text);
    let done = a.features.translate.translation(text, real, to);
    // Its language: chosen, guessed, or found by the service.
    let real = Some(real).filter(|l| !l.is_empty()).or(done.and_then(|t| t.from));
    let done = done.map(|t| t.text.clone());
    let r = card();
    c.fill_round(r, 13.0, Fill::Down(Color(0x1cffffff), Color(0x10ffffff)));
    c.clipped(half(1), |c| c.fill_round(r, 13.0, a.kit.accent.fade(0.16)));
    c.fill_rect(rect(r.x + r.w / 2.0, r.y, 1.0, r.h), Color(0x1affffff));
    if text.is_empty() {
        passage(a, c, 0, "Type or paste a text", FAINT);
    } else {
        passage(a, c, 0, text, TEXT);
    }
    let wait = a.waits.is_some();
    match &done {
        Some(t) => passage(a, c, 1, t, Color::WHITE),
        None if wait => passage(a, c, 1, "Translating…", FAINT),
        None if text.is_empty() => {}
        None => passage(a, c, 1, "Press Enter to translate", FAINT),
    }
    let label = match real {
        Some(l) if from.is_some() => language_name(l).to_string(),
        Some(l) => format!("{}, detected", language_name(l)),
        None => "Detect the language".into(),
    };
    for (i, label, act) in [(0, label, Act::Translate(TranslateAct::PickFrom)), (1, language_name(to).to_string(), Act::Translate(TranslateAct::PickTo))] {
        let h = half(i);
        let w = a.kit.fonts.width(&label, 13.0, Weight::Medium) + 42.0;
        let b = rect(h.x + 16.0, h.bottom() - 44.0, w, 30.0);
        let hover = a.mouse.is_some_and(|m| b.contains(m.0, m.1));
        c.fill_round(b, 15.0, Color(if hover { 0x30ffffff } else { 0x18ffffff }));
        a.kit.line(c, b.x + 13.0, b.y + 15.0, w, &label, 13.0, Weight::Medium, TEXT);
        a.kit.glyphs.draw(c, Glyph::Down, b.right() - 22.0, b.y + 9.5, 12.0, MUTED);
        does(a, b, act);
        let said = if i == 0 { Some(text.to_string()).filter(|t| !t.is_empty()) } else { done.clone() };
        let Some(said) = said else { continue };
        let mut x = h.right() - 16.0 - 30.0;
        let mut acts = vec![(Glyph::Copy, Act::CopyStay(said.clone()))];
        if let Some(l) = (if i == 0 { real } else { Some(to) }).filter(|_| a.speaks) {
            acts.push((Glyph::Volume, Act::Speak(l, said)));
        }
        for (g, act) in acts {
            let b = rect(x, h.bottom() - 44.0, 30.0, 30.0);
            let hover = a.mouse.is_some_and(|m| b.contains(m.0, m.1));
            if hover {
                c.fill_round(b, 15.0, Color(0x24ffffff));
            }
            a.kit.glyphs.center(c, g, b, 16.0, if hover { TEXT } else { MUTED });
            does(a, b, act);
            x -= 34.0;
        }
    }
    seam(a, c, None, Some(Glyph::Swap), Some(Act::Translate(TranslateAct::Swap)));
}

/// The languages to choose from, for one side of the card.
pub fn languages(a: &App, to: bool) -> Vec<Action> {
    let mut v = Vec::new();
    if !to {
        v.push(action(Glyph::Search, "Detect the language", "", Act::Translate(TranslateAct::From(None))));
    }
    let now = if to { None } else { a.features.translate.from };
    v.extend(a.features.translate.languages.iter().map(|l| action(if now == Some(l.1) { Glyph::Check } else { Glyph::Translate }, l.0, "", Act::Translate(if to { TranslateAct::To(l.1) } else { TranslateAct::From(Some(l.1)) }))));
    v
}

#[cfg(test)]
mod tests {
    #[test]
    fn directions() {
        assert!(super::leftward("«سلام»") && !super::leftward("hello سلام"));
    }
}
