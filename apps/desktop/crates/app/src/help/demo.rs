//! A small Zeph that shows what a feature does: words are typed, results
//! come, a key is pressed. It moves by itself, over and over.

use crate::features;
use crate::item::*;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, Kit, MUTED, TEXT};
use crate::ui::skin::Skin;
use paint::canvas::{Canvas, Color, Rect, rect};
use paint::path::{Poly, Stroke, outline, pt, rasterize};
use paint::text::Weight;

/// What stands in the small window after the words were typed.
pub(crate) enum Show {
    /// Titles and what is said beside them, and which of them is chosen.
    Rows(&'static [(&'static str, &'static str)], usize),
    /// What was asked, and the answer in large type.
    Card(&'static str, &'static str),
    /// A curve, drawn from left to right.
    Curve(fn(f32) -> f32),
    /// A colour and its shades.
    Shades(u32, &'static str),
    /// A title, who made it, and how far it is.
    Player(&'static str, &'static str),
    /// Windows side by side, and which of them is chosen.
    Tiles(&'static [&'static str], usize),
}
use Show::*;
pub struct Scene {
    typed: &'static str,
    show: Show,
    keys: &'static str,
    then: &'static str,
}

pub(crate) const fn scene(typed: &'static str, show: Show, keys: &'static str, then: &'static str) -> Scene {
    Scene { typed, show, keys, then }
}

/// What a feature shows of itself.
fn scenes(m: Mode) -> &'static [Scene] {
    features::of(m).filter(|f| f.about().mode == m).map_or(&[], |f| f.scenes())
}

pub fn has(m: Mode) -> bool {
    !scenes(m).is_empty()
}

pub const TALL: f32 = 196.0;
const LETTER: f32 = 0.075;
const FADE: f32 = 0.28;
const LOOK: f32 = 1.5;
const AFTER: f32 = 2.2;
impl Scene {
    /// When the words stand there, when the key goes down, and the end.
    fn times(&self) -> (f32, f32, f32) {
        let typed = 0.5 + self.typed.chars().count() as f32 * LETTER;
        (typed, typed + FADE + LOOK, typed + FADE + LOOK + AFTER)
    }
}

fn at(m: Mode, t: f32) -> Option<(&'static Scene, f32)> {
    let scenes = Some(scenes(m)).filter(|s| !s.is_empty())?;
    let mut t = t % scenes.iter().map(|s| s.times().2).sum::<f32>();
    for s in scenes {
        if t < s.times().2 {
            return Some((s, t));
        }
        t -= s.times().2;
    }
    scenes.first().map(|s| (s, 0.0))
}

/// How long the picture stays as it is, in seconds.
pub fn rest(m: Mode, t: f32) -> f32 {
    const FRAME: f32 = 0.016;
    let Some((s, t)) = at(m, t) else { return 60.0 };
    let (typed, press, end) = s.times();
    let until = |x: f32| (x - t).max(FRAME);
    match t {
        t if t < 0.5 => until(0.5),
        t if t < typed => LETTER - (t - 0.5) % LETTER + 0.002,
        // A curve takes its time.
        t if t < typed + FADE * if matches!(s.show, Curve(_)) { 4.0 } else { 1.0 } => FRAME,
        t if t < press => until(press),
        t if t < press + 0.45 => FRAME,
        _ => until(end),
    }
}

/// Draw it as it is after `t` seconds. Without a time it stands still.
pub fn draw(kit: &mut Kit, skin: &Skin, c: &mut Canvas, r: Rect, m: Mode, t: Option<f32>) {
    let Some((s, t)) = t.map_or_else(|| scenes(m).first().map(|s| (s, 60.0)), |t| at(m, t)) else { return };
    let (typed, press, _) = s.times();
    let icon = m.about().map_or((Glyph::Search, Color::WHITE), |m| (m.glyph, m.color));
    c.fill_round(r, 12.0, Color(0x3a000000));
    c.stroke_round(r, 12.0, 1.0, Color(0x20ffffff));
    let (x, w) = (r.x + 12.0, r.w - 24.0);
    // The field, with the words as far as they are typed.
    let y = r.y + 21.0;
    kit.glyphs.draw(c, icon.0, x, y - 8.5, 17.0, icon.1);
    let n = ((t - 0.5) / LETTER).max(0.0) as usize;
    let words: String = s.typed.chars().take(n).collect();
    let to = if words.is_empty() {
        let hint = m.about().map_or("", |m| m.hint);
        kit.line(c, x + 26.0, y, w - 26.0, hint, 14.0, Weight::Regular, FAINT);
        0.0
    } else {
        kit.line(c, x + 26.0, y, w - 26.0, &words, 14.0, Weight::Medium, TEXT)
    };
    c.fill_rect(rect((x + 26.5 + to).round(), y - 8.0, 1.5, 16.0), kit.accent.mix(Color::WHITE, 0.35));
    c.fill_rect(rect(r.x, r.y + 41.0, r.w, 1.0), Color(0x18ffffff));

    let k = ((t - typed) / FADE).clamp(0.0, 1.0);
    let top = r.y + 48.0 + (1.0 - k) * 5.0;
    if k > 0.0 {
        shown(kit, skin, c, rect(x, top, w, 106.0), s, icon, k, t - typed);
    }
    // The key, which goes down for a moment, and what it does.
    let base = r.bottom() - 21.0;
    if t >= press {
        let since = t - press;
        let down = (since / 0.45).min(1.0);
        let dip = (down * std::f32::consts::PI).sin();
        let k = (since / 0.15).min(1.0);
        let mut x = x;
        for key in s.keys.split('+') {
            let tw = kit.fonts.width(key, 11.5, Weight::Medium);
            let kw = (tw + 14.0).max(24.0);
            let b = rect(x, base - 11.0 + dip * 1.5, kw, 22.0);
            c.fill_round(b, 6.0, Color(0x24ffffff).mix(kit.accent, dip * 0.8).fade(k));
            kit.line(c, b.x + (kw - tw) / 2.0, b.y + 11.0, kw, key, 11.5, Weight::Medium, TEXT.fade(k));
            x += kw + 4.0;
        }
        kit.line(c, x + 6.0, base, r.right() - x - 14.0, s.then, 12.5, Weight::Regular, MUTED.fade(k));
    }
}

fn shown(kit: &mut Kit, skin: &Skin, c: &mut Canvas, r: Rect, s: &Scene, icon: (Glyph, Color), k: f32, since: f32) {
    match &s.show {
        Rows(list, pick) => {
            for (i, (t, n)) in list.iter().enumerate() {
                let b = rect(r.x - 4.0, r.y + i as f32 * 32.0, r.w + 8.0, 30.0);
                if i == *pick && k >= 1.0 {
                    skin.mark(c, b, 8.0, kit.accent);
                }
                let y = b.y + 15.0;
                kit.glyphs.draw(c, icon.0, b.x + 9.0, y - 8.0, 16.0, icon.1.fade(k));
                let nw = kit.fonts.width(n, 12.0, Weight::Regular).min(b.w * 0.5);
                kit.line(c, b.x + 34.0, y, b.w - 52.0 - nw, t, 13.0, Weight::Medium, TEXT.fade(k));
                kit.line(c, b.right() - 10.0 - nw, y, nw + 2.0, n, 12.0, Weight::Regular, MUTED.fade(k));
            }
        }
        Card(asked, answer) => {
            let b = rect(r.x, r.y + 2.0, r.w, 96.0);
            c.fill_round(b, 10.0, Color(0x14ffffff).fade(k));
            let mut middle = |t: &str, y: f32, size: f32, weight, color: Color| {
                let t = kit.fonts.fit(t, size, weight, b.w - 20.0);
                let w = kit.fonts.width(&t, size, weight);
                kit.line(c, b.x + (b.w - w) / 2.0, y, w + 4.0, &t, size, weight, color.fade(k));
            };
            middle(asked, b.y + 28.0, 12.5, Weight::Regular, MUTED);
            middle(answer, b.y + 58.0, if answer.chars().count() > 18 { 17.0 } else { 25.0 }, Weight::Bold, TEXT);
        }
        Curve(f) => {
            let b = rect(r.x, r.y + 2.0, r.w, 96.0);
            c.fill_round(b, 10.0, Color(0x14ffffff).fade(k));
            let mid = b.y + b.h / 2.0;
            c.fill_rect(rect(b.x, mid, b.w, 1.0), Color(0x28ffffff));
            c.fill_rect(rect(b.x + b.w / 2.0, b.y, 1.0, b.h), Color(0x28ffffff));
            let far = (since / (FADE * 3.5)).clamp(0.0, 1.0);
            let n = (far * 90.0) as usize;
            let points: Vec<(f32, f32)> = (0..=n).map(|i| i as f32 / 90.0).map(|v| (b.x + v * b.w, mid - f(v * 2.0 - 1.0) * 34.0)).collect();
            if points.len() > 1 {
                let lines = [Poly { pts: points.iter().map(|p| pt(p.0 * c.scale, p.1 * c.scale)).collect(), closed: false }];
                let m = rasterize(&outline(&lines, 2.2 * c.scale, Stroke::ROUND), false, c.w, c.h);
                c.draw_mask(&m, Color::rgb(0xff5d8f));
            }
        }
        Shades(v, name) => {
            let color = Color::rgb(*v);
            let b = rect(r.x, r.y + 2.0, r.w, 62.0);
            c.fill_round(b, 10.0, color.fade(k));
            let dark = (*v >> 16 & 255) * 3 + (*v >> 8 & 255) * 6 + (*v & 255) < 1500;
            kit.line(c, b.x + 14.0, b.y + 31.0, b.w - 20.0, name, 19.0, Weight::Bold, Color(if dark { 0xfffefefe } else { 0xff101010 }).fade(k));
            let w = (r.w - 4.0 * 7.0) / 8.0;
            for i in 0..8 {
                let m = i as f32 / 7.0;
                let shade = if m < 0.5 { color.mix(Color(0xff000000), 0.7 - m * 1.4) } else { color.mix(Color(0xfffefefe), m * 1.4 - 0.7) };
                c.fill_round(rect(r.x + i as f32 * (w + 4.0), r.y + 70.0, w, 28.0), 6.0, shade.fade(k));
            }
        }
        Player(title, by) => {
            let b = rect(r.x, r.y + 4.0, 78.0, 78.0);
            c.fill_round(b, 9.0, icon.1.fade(0.35 * k));
            kit.glyphs.center(c, if by.contains("podcast") { Glyph::Mic } else { icon.0 }, b, 34.0, TEXT.fade(k));
            kit.line(c, b.right() + 14.0, b.y + 16.0, r.w - 96.0, title, 15.0, Weight::Bold, TEXT.fade(k));
            kit.line(c, b.right() + 14.0, b.y + 37.0, r.w - 96.0, by, 12.5, Weight::Regular, MUTED.fade(k));
            let bar = rect(b.right() + 14.0, b.y + 60.0, r.w - 100.0, 4.0);
            c.fill_round(bar, 2.0, Color(0x2affffff).fade(k));
            c.fill_round(rect(bar.x, bar.y, bar.w * 0.4, 4.0), 2.0, kit.accent.fade(k));
        }
        Tiles(names, pick) => {
            let w = (r.w - 16.0) / 3.0;
            for (i, n) in names.iter().enumerate() {
                let b = rect(r.x + i as f32 * (w + 8.0), r.y + 2.0, w, 98.0);
                if i == *pick && k >= 1.0 {
                    skin.mark(c, b, 9.0, kit.accent);
                }
                let t = rect(b.x + 7.0, b.y + 7.0, b.w - 14.0, 58.0);
                c.fill_round(t, 5.0, Color(0x22ffffff).fade(k));
                c.fill_round(rect(t.x, t.y, t.w, 9.0), 4.0, Color(0x26ffffff).fade(k));
                for j in 0..3 {
                    c.fill_round(rect(t.x + 7.0, t.y + 17.0 + j as f32 * 12.0, (t.w - 14.0) * [0.8, 0.55, 0.68][(i + j) % 3], 4.0), 2.0, Color(0x2effffff).fade(k));
                }
                let nw = kit.fonts.width(n, 12.0, Weight::Medium).min(b.w - 8.0);
                kit.line(c, b.x + (b.w - nw) / 2.0, b.y + 81.0, nw + 2.0, n, 12.0, Weight::Medium, TEXT.fade(k));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_feature_is_shown_and_ends() {
        for m in MODES {
            assert!(has(m.mode), "{}", m.name);
            let mut t = 0.0;
            let mut steps = 0;
            while t < 60.0 {
                let r = rest(m.mode, t);
                assert!(r > 0.0 && r < 10.0, "{}: {r} at {t}", m.name);
                t += r;
                steps += 1;
            }
            assert!(steps < 3000, "{}: {steps}", m.name);
        }
        // What the sums say is what they are.
        for s in scenes(Mode::Maths) {
            if let Card(_, want) = s.show {
                assert_eq!(engine::maths::answer(s.typed, 0.0).map(|a| a.result.replace(" or ", ", ")).as_deref(), Some(want), "{}", s.typed);
            }
        }
    }
}
