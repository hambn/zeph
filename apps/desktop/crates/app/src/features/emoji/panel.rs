use super::list::set;
use crate::item::{Act, Art, Details, Icon, action};
use crate::launcher::App;
use crate::ui::art::{does, over};
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{CHOSEN, HOVER};
use host::Clip;
use paint::canvas::{Canvas, Rect, rect};

/// An emoji.
pub fn details(a: &App, i: u16, d: &mut Details) {
    let fact = |d: &mut Details, k: &str, v: String| d.facts.push((k.into(), v));
    let e = &set(a).all[i as usize];
    let t = e.toned(a.features.emoji.tone);
    d.art = Art::Emoji(i);
    d.title = e.title();
    fact(d, "Group", set(a).groups[e.group as usize].to_string());
    fact(d, "Code", t.chars().map(|c| format!("U+{:04X}", c as u32)).collect::<Vec<_>>().join(" "));
    d.acts.push(action(Glyph::Copy, "Copy", "Enter", Act::Copy(Clip::Text(t.clone()))));
    if e.tones {
        d.acts.push(action(Glyph::Swap, "Next skin tone", "Ctrl+Enter", Act::Tone((a.features.emoji.tone + 1) % 6)));
    }
    d.acts.push(action(Glyph::Plus, "Copy, and stay", "Ctrl+Shift+Enter", Act::CopyStay(t)));
    d.acts.push(action(Glyph::Text, "Copy its name", "Ctrl+Shift+C", Act::Copy(Clip::Text(e.name.into()))));
}

/// It, large, with its skin tones.
pub fn picture(a: &mut App, c: &mut Canvas, i: u16, p: Rect, y: f32) -> f32 {
    let e = &set(a).all[i as usize];
    let big = Icon::Emoji(e.toned(a.features.emoji.tone));
    a.kit.icon(c, &big, rect(p.x + (p.w - 112.0) / 2.0, y, 112.0, 112.0));
    let mut y = y + 122.0;
    if e.tones {
        let x = p.x + (p.w - 6.0 * 44.0) / 2.0;
        for t in 0..6 {
            let r = rect(x + t as f32 * 44.0 + 2.0, y, 40.0, 40.0);
            if t == a.features.emoji.tone || over(a, r) {
                c.fill_round(r, 10.0, if t == a.features.emoji.tone { CHOSEN } else { HOVER });
            }
            a.kit.icon(c, &Icon::Emoji(e.toned(t)), r.inset(5.0));
            does(a, r, Act::Tone(t));
        }
        y += 52.0;
    }
    y
}
