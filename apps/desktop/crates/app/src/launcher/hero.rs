//! The wide card above the list, for answers that are two things side by
//! side: a moment in two places, a text in two languages.

use crate::item::{Act, Row, What};
use crate::launcher::{App, view};
use crate::tools::{convert, translate};
use crate::ui::art::does;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::TEXT;
use engine::convert::Clocks;
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::text::Weight;

#[derive(Clone, Debug)]
pub enum Hero {
    Clocks(Clocks),
    /// From, to, and the text.
    Words(Option<&'static str>, &'static str, String),
}

const HIGH: f32 = 188.0;

/// What there is to show, by the selected row or the first.
pub fn of(a: &App) -> Option<Hero> {
    let read = |r: &Row| match &r.what {
        What::Clock(c) => Some(Hero::Clocks(c.clone())),
        What::Translate(f, t, s) => Some(Hero::Words(*f, t, s.clone())),
        _ => None,
    };
    let first = a.list.rows.first().and_then(read)?;
    Some(a.list.rows.get(a.list.sel).and_then(read).unwrap_or(first))
}

/// How much of the window it takes from the list.
pub fn room(a: &App) -> f32 {
    if a.hero.is_some() && !a.is_home() { HIGH + 10.0 } else { 0.0 }
}

pub(crate) fn card() -> Rect {
    let o = view::origin();
    rect(o.x, o.y, o.w, HIGH)
}

pub(crate) fn half(i: usize) -> Rect {
    let r = card();
    rect(r.x + i as f32 * r.w / 2.0, r.y, r.w / 2.0, r.h)
}

pub fn draw(a: &mut App, c: &mut Canvas) {
    let r = card();
    let Some(h) = a.hero.clone() else { return };
    match h {
        Hero::Clocks(k) => convert::card::draw(a, c, &k),
        Hero::Words(from, to, text) => translate::card::draw(a, c, from, to, &text),
    }
    let chosen = a.list.sel == 0 && matches!(a.hero, Some(Hero::Clocks(_)));
    c.stroke_round(r, 13.0, 1.0, Fill::Down(Color(if chosen { 0x70ffffff } else { 0x2cffffff }), Color(if chosen { 0x40ffffff } else { 0x12ffffff })));
}

/// The round button on the seam.
pub(crate) fn seam(a: &mut App, c: &mut Canvas, text: Option<&str>, glyph: Option<Glyph>, act: Option<Act>) {
    let r = card();
    let w = text.map_or(34.0, |t| a.kit.fonts.width(t, 12.0, Weight::Medium) + 22.0);
    let b = rect(r.x + r.w / 2.0 - w / 2.0, r.y + if text.is_some() { 88.0 } else { 58.0 }, w, if text.is_some() { 26.0 } else { 34.0 });
    let hover = act.is_some() && a.pointer.at.is_some_and(|m| b.contains(m.0, m.1));
    c.fill_round(b, b.h / 2.0, Color(if hover { 0xff3b404b } else { 0xf0262a32 }));
    c.stroke_round(b, b.h / 2.0, 1.0, Fill::Down(Color(0x40ffffff), Color(0x18ffffff)));
    if let Some(t) = text {
        a.kit.middle(c, b, t, 12.0, Weight::Medium, TEXT);
    }
    if let Some(g) = glyph {
        a.kit.glyphs.center(c, g, b, 17.0, if hover { TEXT } else { Color(0xd0f0f2f6) });
    }
    if let Some(act) = act {
        does(a, b, act);
    }
}
