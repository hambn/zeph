use super::acts::ColorAct;
use super::list::pair;
use crate::item::{Act, Art, Details, Mode, action};
use crate::launcher::App;
use crate::ui::art::{does, over};
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, MUTED, TEXT};
use engine::colors::Shade;
use host::Clip;
use paint::canvas::{Canvas, Color, Rect, rect};
use paint::text::Weight;

/// A colour, ready to copy.
pub fn details(a: &mut App, c: u32, d: &mut Details) {
    let s = Shade::rgb(c);
    if let Some((_, b)) = pair(a.field.text.trim()).filter(|p| p.0.code() == c) {
        a.features.colours.second = Some(b.code());
    }
    d.art = Art::Color(c);
    d.title = String::new();
    d.acts.push(action(Glyph::Copy, format!("Copy {}", s.to_hex()), "Enter", Act::Copy(Clip::Text(s.to_hex()))));
    d.acts.push(action(Glyph::Swap, "Compare the next with this", "Ctrl+Enter", Act::Color(ColorAct::Compare(c))));
    d.acts.push(action(Glyph::Pipette, "Pick from the screen", "Ctrl+Shift+P", Act::Color(ColorAct::Pick)));
    if a.features.colours.colors.contains(&c) {
        d.acts.push(action(Glyph::Trash, "Forget it", "Ctrl+Delete", Act::Color(ColorAct::Forget(c))));
    }
}

/// Picking one from the screen.
pub fn pick(d: &mut Details) {
    d.about = "The launcher steps aside while you point. The colour is kept here, with every format to copy.".into();
    d.acts.push(action(Glyph::Pipette, "Pick a colour", "Enter", Act::Color(ColorAct::Pick)));
}

const SOFT: Color = Color(0xd8f4f5f7);

/// Its swatch, contrast, shades and formats.
pub fn picture(a: &mut App, c: &mut Canvas, k: u32, r: Rect) -> f32 {
    let me = Shade::rgb(k);
    let black = Shade::rgb(0);
    let white = Shade::rgb(0xffffff);
    let ink = |s: &Shade| if s.contrast(&black) > 9.0 { Color(0xe0101216) } else { Color::WHITE };
    let other = a.features.colours.second.filter(|s| *s != k).map(Shade::rgb);
    let mut y = r.y - 4.0;
    let shown: Vec<Shade> = [Some(me), other].into_iter().flatten().collect();
    let w = (r.w - 8.0 * (shown.len() - 1) as f32) / shown.len() as f32;
    for (n, s) in shown.iter().enumerate() {
        let b = rect(r.x + n as f32 * (w + 8.0), y, w, 92.0);
        c.fill_round(b, 11.0, Color::rgb(s.code()));
        c.stroke_round(b, 11.0, 1.0, Color(0x30ffffff));
        let (name, same) = s.name();
        a.kit.line(c, b.x + 13.0, b.bottom() - 34.0, w - 26.0, &if same { name } else { format!("Near {}", name.to_lowercase()) }, 12.5, Weight::Medium, ink(s).fade(0.75));
        a.kit.line(c, b.x + 13.0, b.bottom() - 16.0, w - 26.0, &s.to_hex(), 16.0, Weight::Medium, ink(s));
    }
    if other.is_some() {
        let b = rect(r.x + r.w / 2.0 - 16.0, y + 30.0, 32.0, 32.0);
        c.fill_round(b, 16.0, if over(a, b) { Color::rgb(0x3a3e47) } else { Color::rgb(0x24272d) });
        c.stroke_round(b, 16.0, 1.0, Color(0x40ffffff));
        a.kit.glyphs.center(c, Glyph::Swap, b, 17.0, TEXT);
        does(a, b, Act::Color(ColorAct::Swap(k)));
    }
    y += 102.0;
    // How well one reads on the other; alone, on white and on black.
    match other {
        Some(o) => {
            let v = me.contrast(&o);
            let t = format!("{:.2}", (v * 100.0).floor() / 100.0);
            let tw = a.kit.line(c, r.x + 4.0, y + 15.0, 100.0, &t, 24.0, Weight::Light, TEXT);
            a.kit.line(c, r.x + 8.0 + tw, y + 18.0, 30.0, ": 1", 13.0, Weight::Regular, FAINT);
            let mut x = r.x + tw + 44.0;
            for (name, least) in [("AA large", 3.0), ("AA", 4.5), ("AAA", 7.0)] {
                let ok = v >= least;
                let tone = if ok { Color::rgb(0x4ade80) } else { Color::rgb(0xff8080) };
                let bw = a.kit.fonts.width(name, 12.0, Weight::Medium) + 30.0;
                let b = rect(x, y + 4.0, bw, 24.0);
                c.fill_round(b, 12.0, tone.fade(0.14));
                a.kit.glyphs.draw(c, if ok { Glyph::Check } else { Glyph::Close }, b.x + 7.0, b.y + 6.0, 12.0, tone);
                a.kit.line(c, b.x + 22.0, b.y + 12.0, bw, name, 12.0, Weight::Medium, tone);
                x += bw + 5.0;
            }
            a.kit.right(c, r.right() - 2.0, y + 16.0, 90.0, &format!("APCA {:.0}", me.apca(&o)), 12.5, Weight::Medium, MUTED);
        }
        None => {
            let half = (r.w - 8.0) / 2.0;
            for (n, (g, on)) in [(white, "white"), (black, "black")].into_iter().enumerate() {
                let b = rect(r.x + n as f32 * (half + 8.0), y + 1.0, half, 30.0);
                c.fill_round(b, 9.0, Color::rgb(g.code()));
                c.stroke_round(b, 9.0, 1.0, Color(0x28ffffff));
                a.kit.line(c, b.x + 11.0, b.y + 15.0, 100.0, &format!("On {on}"), 13.0, Weight::Medium, Color::rgb(k));
                let v = me.contrast(&g);
                let grade = if v >= 7.0 { "AAA" } else if v >= 4.5 { "AA" } else if v >= 3.0 { "AA large" } else { "poor" };
                a.kit.right(c, b.right() - 11.0, b.y + 15.0, 110.0, &format!("{v:.1}  {grade}"), 12.0, Weight::Medium, if n == 0 { Color(0xb0101216) } else { Color(0xb0ffffff) });
            }
        }
    }
    y += 40.0;
    let steps = me.ramp();
    let sw = r.w / steps.len() as f32;
    let strip = rect(r.x, y, r.w, 26.0);
    for (n, s) in steps.iter().enumerate() {
        let b = rect(r.x + n as f32 * sw, y, sw, 26.0);
        let hover = over(a, b);
        c.fill_round(if hover { rect(b.x, b.y - 2.0, b.w - 2.0, 30.0) } else { rect(b.x, b.y, b.w - 2.0, 26.0) }, 6.0, Color::rgb(s.code()));
        does(a, b, Act::Type(Mode::Colors, s.to_hex()));
    }
    y = strip.bottom() + 10.0;
    let half = (r.w - 6.0) / 2.0;
    for (n, (name, v)) in me.formats().into_iter().skip(1).enumerate() {
        let b = rect(r.x + (n % 2) as f32 * (half + 6.0), y + (n / 2) as f32 * 40.0, half, 36.0);
        c.fill_round(b, 9.0, if over(a, b) { Color(0x22ffffff) } else { Color(0x10ffffff) });
        a.kit.line(c, b.x + 10.0, b.y + 11.0, half, name, 10.0, Weight::Medium, FAINT);
        let inside = v.split_once('(').map_or(v.as_str(), |p| p.1.trim_end_matches(')'));
        a.kit.line(c, b.x + 10.0, b.y + 25.0, half - 18.0, inside, 12.5, Weight::Medium, SOFT);
        does(a, b, Act::CopyStay(v));
    }
    y + 3.0 * 40.0 - 6.0
}
