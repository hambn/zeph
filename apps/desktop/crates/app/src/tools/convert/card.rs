//! The wide card of a moment in two places, and the sky behind it.

use crate::item::{Act, Icon};
use crate::launcher::{App, Hit};
use crate::launcher::hero::{Hero, card, half, seam};
use crate::ui::glyphs::Glyph;
use engine::convert::Clocks;
use engine::time::Local;
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::text::Weight;

/// The colour of the sky through the day.
fn sky(minute: i64) -> (Color, Color) {
    const KEYS: [(f32, u32, u32); 9] = [
        (0.0, 0x0d1026, 0x1a1f48),
        (5.0, 0x131737, 0x2c2a5c),
        (6.8, 0x35407e, 0xa8644f),
        (8.5, 0x2a62ab, 0x4a86c4),
        (13.0, 0x2468b8, 0x3f86cc),
        (16.5, 0x2b60a8, 0x5a83b4),
        (18.6, 0x3c3d78, 0xb0633f),
        (20.5, 0x151a3c, 0x2f2a5e),
        (24.0, 0x0d1026, 0x1a1f48),
    ];
    let h = minute as f32 / 60.0;
    let i = KEYS.iter().rposition(|k| k.0 <= h).unwrap_or(0).min(KEYS.len() - 2);
    let (a, b) = (KEYS[i], KEYS[i + 1]);
    let t = (h - a.0) / (b.0 - a.0);
    (Color::rgb(a.1).mix(Color::rgb(b.1), t), Color::rgb(a.2).mix(Color::rgb(b.2), t))
}

fn line(i: usize) -> Rect {
    let h = half(i);
    rect(h.x + 22.0, h.bottom() - 62.0, h.w - 44.0, 30.0)
}

fn minute(l: &Local) -> i64 {
    (l.hour * 60 + l.minute) as i64
}

/// The pointer on one of the days: that is the time to show there.
pub fn drag(a: &mut App, i: usize, x: f32) {
    let Some(Hero::Clocks(k)) = a.hero.clone() else { return };
    let r = line(i);
    let want = (((x - r.x) / r.w).clamp(0.0, 1.0) * 96.0).round() as i64 * 15;
    let zone = if i == 0 { &k.from.zone } else { &k.to.zone };
    let shift = want.min(1439) - minute(&Local::at(zone, k.at));
    if shift != a.tools.convert.shift {
        a.tools.convert.shift = shift;
        a.rebuild(true);
    }
}

pub(crate) fn draw(a: &mut App, c: &mut Canvas, k: &Clocks) {
    let at = k.at + a.tools.convert.shift * 60;
    for (i, s) in [&k.from, &k.to].into_iter().enumerate() {
        let h = half(i);
        let l = Local::at(&s.zone, at);
        let m = minute(&l);
        let (top, bottom) = sky(m);
        // The half is cut from the whole card, whose corners are round.
        c.clipped(h, |c| {
            c.fill_round(card(), 13.0, Fill::Down(top.fade(0.92), bottom.fade(0.92)));
            let dark = ((m as f32 / 60.0 - 12.5).abs() - 6.0).clamp(0.0, 1.5) / 1.5;
            for n in 0..26u32 {
                // Always the same stars.
                let v = n.wrapping_mul(2654435761).rotate_left(7);
                let (x, y) = (h.x + (v % 1000) as f32 / 1000.0 * h.w, h.y + (v / 1000 % 1000) as f32 / 1000.0 * 118.0);
                let d = 1.0 + (v % 3) as f32 * 0.5;
                c.fill_round(rect(x, y, d, d), d / 2.0, Color::WHITE.fade(dark * (0.15 + (v % 5) as f32 * 0.09)));
            }
        });
        let soft = Color(0xb8ffffff);
        let x = h.x + 22.0;
        let w = a.kit.line(c, x, h.y + 30.0, 190.0, &s.name, 19.0, Weight::Bold, Color::WHITE);
        if let Some(e) = flag(&s.country) {
            a.kit.icon(c, &Icon::Emoji(e), rect(x + w + 8.0, h.y + 20.0, 20.0, 20.0));
        }
        let date = format!("{}, {} {}", &l.date.weekday()[..3], l.date.day, &engine::time::MONTHS[l.date.month as usize - 1][..3]);
        let zone = if l.zone.starts_with(['+', '-']) { format!("UTC{}", apart(l.offset / 60)) } else { l.zone.clone() };
        a.kit.line(c, x, h.y + 54.0, 220.0, &format!("{zone}  ·  {date}"), 13.0, Weight::Medium, soft);
        a.kit.right(c, h.right() - 22.0, h.y + 38.0, 200.0, &l.clock(), 36.0, Weight::Light, Color::WHITE);
        // The day, with the usual hours of work a little brighter.
        let r = line(i);
        let to = |m: f32| r.x + m / 1440.0 * r.w;
        c.fill_round(rect(to(540.0), r.y + 4.0, to(1020.0) - to(540.0), 22.0), 5.0, Color(0x1cffffff));
        for t in 0..=48 {
            let tall = if t % 12 == 0 { 16.0 } else if t % 2 == 0 { 9.0 } else { 5.0 };
            let x = to(t as f32 * 30.0).round() - 0.5;
            c.fill_rect(rect(x, r.y + 15.0 - tall / 2.0, 1.0, tall), Color(if t % 12 == 0 { 0xb0ffffff } else { 0x5cffffff }));
            if t % 12 == 0 {
                a.kit.middle(c, rect(x - 20.0, r.y + 32.0, 41.0, 16.0), &(t / 2).to_string(), 11.5, Weight::Medium, soft);
            }
        }
        let hx = to(m as f32);
        let held = a.pointer.pressed == Some(Hit::Ruler(i));
        let b = rect(hx - 11.0, r.y + 4.0, 22.0, 22.0).inset(if held { -2.0 } else { 0.0 });
        c.shadow(b, b.h / 2.0, 10.0, 3.0, Color(0x80000000));
        c.fill_round(b, b.h / 2.0, Color::WHITE);
        let day = (390..1140).contains(&m);
        a.kit.glyphs.center(c, if day { Glyph::Sun } else { Glyph::Moon }, b, 14.0, if day { Color::rgb(0xd98414) } else { Color::rgb(0x3a3f86) });
        a.pointer.hits.push((rect(r.x - 14.0, r.y - 6.0, r.w + 28.0, 46.0), Hit::Ruler(i)));
    }
    let far = (Local::at(&k.to.zone, at).offset - Local::at(&k.from.zone, at).offset) / 60;
    if a.tools.convert.shift != 0 {
        seam(a, c, Some(if k.now { "Now" } else { "Back" }), None, Some(Act::Shift(0)));
    } else {
        seam(a, c, Some(&format!("{} h", apart(far))), None, None);
    }
}

/// Minutes as "+5:30".
fn apart(m: i32) -> String {
    let sign = if m < 0 { "−" } else { "+" };
    if m % 60 == 0 { format!("{sign}{}", m.abs() / 60) } else { format!("{sign}{}:{:02}", m.abs() / 60, m.abs() % 60) }
}

/// The emoji of a country, out of its two letters.
pub fn flag(code: &str) -> Option<String> {
    let b = code.as_bytes();
    (b.len() == 2 && b.iter().all(u8::is_ascii_uppercase)).then(|| b.iter().filter_map(|l| char::from_u32(0x1f1e6 + (l - b'A') as u32)).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn flags() {
        assert_eq!(super::flag("JP").as_deref(), Some("🇯🇵"));
        assert_eq!(super::flag(""), None);
    }
}
