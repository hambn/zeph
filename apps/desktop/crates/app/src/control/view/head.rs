//! The top of a page, and the guide of a tool.

use super::{WIDEST, bar, column, over, page_view, turn};
use super::controls::{switch, undo};
use super::side::nav_face;
use crate::control::{ControlApp, Do, Hit, Nav, Scrolls};
use crate::item::Mode;
use crate::prefs;
use crate::ui::doc::{self, Block};
use crate::ui::kit::{MUTED, TEXT};
use paint::canvas::{Canvas, Color, rect};
use paint::text::Weight;
use std::rc::Rc;

/// The top of a page, with its name.
pub(super) const HEAD: f32 = 92.0;

pub(super) fn head(a: &mut ControlApp, c: &mut Canvas) {
    let panel = a.panel;
    let (x, wide) = column(a);
    let (right, top) = (x + wide, panel.y);
    let (name, glyph, color, on) = nav_face(a, a.at);
    let about = a.about_of(a.at);
    let key = match a.at {
        Nav::Prefs(i) => a.pages[i].mode.and_then(|m| m.about()).map(prefs::switch),
        Nav::Models => Some(crate::models::OCR_ENABLED.into()),
        Nav::SttModels => Some(crate::models::STT_ENABLED.into()),
        Nav::TtsModels => Some(crate::models::TTS_ENABLED.into()),
        _ => None,
    };
    let y = top + 44.0;
    match a.face.clone().filter(|_| a.at == Nav::Setup) {
        Some(p) => c.picture(&p, rect(x - 2.0, y - 17.0, 34.0, 34.0), 8.0),
        None => a.kit.glyphs.draw(c, glyph, x, y - 15.0, 30.0, color.fade(if on { 1.0 } else { 0.5 })),
    }
    let w = a.kit.line(c, x + 44.0, y - 10.0, 400.0, name, 19.0, Weight::Bold, TEXT);
    if let Some(k) = key.clone().filter(|_| !on) {
        undo(a, c, x + 44.0 + w, y - 10.0, Do::Reset(vec![k]), panel);
    }
    // As far as what stands at the right of it.
    let taken = if a.tool().is_some() { 266.0 } else if key.is_some() { 60.0 } else { 0.0 };
    let room = (right - taken - x - 56.0).min(if a.tool().is_some() { 300.0 } else { 460.0 });
    let off_note = match a.at {
        Nav::Models => "Turned off: OCR is disabled everywhere (Files, Clipboard and the OCR tool)",
        Nav::SttModels => "Turned off: Speech to text is disabled everywhere and uses zero resources",
        Nav::TtsModels => "Turned off: Local Text-to-Speech voices are disabled",
        _ => "Turned off: not listed, not loaded, and it costs nothing",
    };
    a.kit.line(c, x + 44.0, y + 12.0, room, if on { about } else { off_note }, 13.0, Weight::Regular, MUTED);
    if let Some(k) = key {
        switch(a, c, right - 42.0 - 36.0, y, on, Hit::Switch(k), panel);
    }
    if a.tool().is_some() {
        let names = ["Settings", "How it works"];
        let w = names.map(|t| a.kit.fonts.width(t, 13.0, Weight::Medium) + 24.0);
        let plate = rect(right - 42.0 - 36.0 - 18.0 - w[0] - w[1] - 4.0, y - 15.0, w[0] + w[1] + 4.0, 30.0);
        c.fill_round(plate, 9.0, Color(0x2a000000));
        c.stroke_round(plate, 9.0, 1.0, Color(0x18ffffff));
        let k = turn(a, "guide", a.guide as u8 as f32).clamp(0.0, 1.0);
        c.fill_round(rect(plate.x + 2.0 + k * w[0], plate.y + 2.0, w[0] + (w[1] - w[0]) * k, 26.0), 7.5, Color(0x30ffffff));
        for (i, t) in names.iter().enumerate() {
            let s = rect(plate.x + 2.0 + i as f32 * w[0], plate.y + 2.0, w[i], 26.0);
            a.kit.middle(c, s, t, 13.0, Weight::Medium, if a.guide == (i == 1) || over(a, s, panel) { TEXT } else { MUTED });
            a.hits.push((s, panel, Hit::Guide(i == 1)));
        }
    }
}

/// How a tool works: what is in the launcher's help, to read here.
pub(super) fn guide(a: &mut ControlApp, c: &mut Canvas, m: Mode, doc: &Rc<Vec<Block>>) {
    let view = page_view(a);
    let w = (view.w - 72.0).min(WIDEST - 40.0);
    let r = rect(view.x + ((view.w - w) / 2.0).floor(), view.y + 2.0, w, view.h - 12.0);
    let id = m.about().map_or(String::new(), |m| m.id());
    let mouse = a.mouse.filter(|_| a.menu.is_none());
    let press = doc::paint(&mut a.kit, &a.skin, a.animate, &mut a.reader, c, &id, doc, r, mouse);
    a.reads.clear();
    for (r, act) in press {
        a.hits.push((r, view, Hit::Read(a.reads.len())));
        a.reads.push(act);
    }
    bar(a, c, Scrolls::Read, a.panel.right() - 9.0, r, a.reader.scroll.at, a.reader.total());
}
