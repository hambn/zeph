//! The sidebar: the pages, or what a search found.

use super::{GAP, NAV, bar, over, side_view, split, turn};
use super::controls::write;
use crate::control::{ControlApp, FIND, Found, Hit, INSET, Nav, Scrolls};
use crate::prefs;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, HOVER, MUTED, TEXT};
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::text::Weight;

const NAV_ROW: f32 = 26.5;

pub(super) const NAV_TOP: f32 = 58.0;

pub fn nav_face(a: &ControlApp, n: Nav) -> (&'static str, Glyph, Color, bool) {
    let quiet = Color::rgb(0x9aa4b2);
    match n {
        Nav::Prefs(i) => {
            let p = &a.pages[i];
            let enabled = p.mode.and_then(|m| m.about()).is_none_or(|m| {
                a.on(&prefs::switch(m))
                    && (m.mode != crate::item::Mode::Ocr || a.on(crate::models::OCR_ENABLED))
                    && (m.mode != crate::item::Mode::Stt || a.on(crate::models::STT_ENABLED))
            });
            (p.name, p.glyph, p.color, enabled)
        }
        Nav::Installed => ("Installed",Glyph::Stack,quiet,true),
        Nav::Storage => ("Storage",Glyph::Folder,quiet,true),
        Nav::Models => ("OCR models", Glyph::Scan, Color::rgb(0x34d399), a.on(crate::models::OCR_ENABLED)),
        Nav::SttModels => ("Speech models", Glyph::Mic, Color::rgb(0x38bdf8), a.on(crate::models::STT_ENABLED)),
        Nav::TtsModels => ("Text to speech", Glyph::Volume, Color::rgb(0xa78bfa), a.on(crate::models::TTS_ENABLED)),
        Nav::Browse => ("Discover", Glyph::Globe, Color::rgb(0x5aa9ff), true),
        Nav::Extensions => ("Extensions", Glyph::Puzzle, Color::rgb(0x4cc38a), true),
        Nav::Setup => ("Zeph", Glyph::Gear, quiet, true),
        Nav::Shortcuts => ("Shortcuts", Glyph::Keyboard, Color::rgb(0x8ab4ff), true),
        Nav::Load => ("Resources", Glyph::Pulse, Color::rgb(0xff8a65), true),
        Nav::Changed => ("Reset", Glyph::Restart, quiet, true),
        Nav::Data => ("Data and files", Glyph::Stack, quiet, true),
        Nav::About => ("About", Glyph::Help, quiet, true),
        Nav::Update => ("Updates", Glyph::Download, Color::rgb(0x5aa9ff), true),
    }
}

/// Where a page stands on the left, before scrolling.
fn nav_y(a: &ControlApp, i: usize) -> f32 {
    let gaps = a.parts.iter().filter(|p| i >= p.0).count();
    // Not right under the field above.
    8.0 + i as f32 * NAV_ROW + gaps as f32 * GAP
}

pub fn show_nav(a: &mut ControlApp) {
    let i = a.nav.iter().position(|n| *n == a.at).unwrap_or(0);
    let (y, view) = (nav_y(a, i), side_view(a).h);
    if y < a.side.to {
        a.side.to = (y - GAP).max(0.0);
    } else if y + NAV_ROW + 12.0 > a.side.to + view {
        a.side.to = y + NAV_ROW + 12.0 - view;
    }
}

pub(super) fn side(a: &mut ControlApp, c: &mut Canvas) {
    let panel = a.panel;
    let r = rect(panel.x + 12.0, panel.y + 14.0, NAV - 24.0, 32.0);
    let on = a.typing.as_deref() == Some(FIND);
    c.fill_round(r, 16.0, Color(if on { 0x26ffffff } else { 0x16ffffff }));
    c.stroke_round(r, 16.0, 1.0, if on { Fill::Solid(a.kit.accent.fade(0.9)) } else { Fill::Down(Color(0x24ffffff), Color(0x0cffffff)) });
    a.kit.glyphs.draw(c, Glyph::Search, r.x + 10.0, r.y + 8.0, 16.0, MUTED);
    let text = rect(r.x + INSET.0, r.y, r.w - INSET.0 - 30.0, r.h);
    let field = if on { a.field.clone() } else { a.find.clone() };
    write(a, c, text, &field, on, "Search Zeph", FAINT);
    a.hits.push((r, panel, Hit::Find));
    a.gather();
    let view = side_view(a);
    if !a.sought().is_empty() {
        let x = rect(r.right() - 27.0, r.y + 6.0, 20.0, 20.0);
        let hover = over(a, x, panel);
        if hover {
            c.fill_round(x, 10.0, Color(0x24ffffff));
        }
        a.kit.glyphs.center(c, Glyph::Close, x, 11.0, if hover { TEXT } else { MUTED });
        a.hits.push((x, panel, Hit::Clear));
        results(a, c, view);
        return;
    }

    let n = a.nav.len();
    a.side_total = nav_y(a, n - 1) + NAV_ROW + 12.0;
    c.scrolled(view, a.side.at.clamp(0.0, 14.0), (a.side_total - view.h - a.side.at).clamp(0.0, 18.0), |c| {
        let off = view.y - a.side.at;
        for (i, t) in a.parts.clone() {
            a.kit.line(c, panel.x + 22.0, off + nav_y(a, i) - 9.0, 150.0, t, 11.5, Weight::Medium, FAINT);
        }
        // The highlight glides from one page to the next.
        let at = a.nav.iter().position(|n| *n == a.at).unwrap_or(0);
        let y = turn(a, "nav", nav_y(a, at) / 100.0) * 100.0;
        a.skin.mark(c, rect(panel.x + 10.0, off + y, NAV - 20.0, NAV_ROW), 8.0, a.kit.accent);
        for i in 0..n {
            let r = rect(panel.x + 10.0, off + nav_y(a, i), NAV - 20.0, NAV_ROW);
            let (name, glyph, color, on) = nav_face(a, a.nav[i]);
            if over(a, r, view) && i != at {
                c.fill_round(r, 8.0, HOVER);
            }
            let k = if on { 1.0 } else { 0.4 };
            match a.face.clone().filter(|_| a.nav[i] == Nav::Setup) {
                Some(p) => c.picture(&p, rect(r.x + 9.0, r.y + 4.5, 18.0, 18.0), 4.0),
                None => a.kit.glyphs.draw(c, glyph, r.x + 10.0, r.y + 6.0, 16.0, color.fade(k)),
            }
            a.kit.line(c, r.x + 35.0, r.y + NAV_ROW / 2.0, 150.0, name, 13.5, Weight::Medium, TEXT.fade(k));
            a.hits.push((r, view, Hit::Page(a.nav[i])));
        }
    });
    bar(a, c, Scrolls::Side, split(a) - 6.0, view, a.side.at, a.side_total);
}

/// Where each line of a search stands on the left, and how high it is.
fn places(list: &[Found]) -> Vec<(f32, f32)> {
    let mut y = 4.0;
    list.iter()
        .enumerate()
        .map(|(i, f)| {
            let h = match f {
                Found::Part(_) => 34.0,
                Found::Page(_) => {
                    y += if i > 0 { 8.0 } else { 0.0 };
                    NAV_ROW
                }
                _ => 25.0,
            };
            let at = (y, h);
            y += h;
            at
        })
        .collect()
}

/// Bring the chosen result into sight.
pub fn show_found(a: &mut ControlApp) {
    let list = a.found();
    let Some(i) = list.iter().position(|f| Some(f) == a.chosen.as_ref()) else { return };
    let ((y, h), view) = (places(&list)[i], side_view(a).h);
    if y < a.side.to {
        a.side.to = (y - GAP).max(0.0);
    } else if y + h + 12.0 > a.side.to + view {
        a.side.to = y + h + 12.0 - view;
    }
}

/// What the search finds, in the place of the pages.
fn results(a: &mut ControlApp, c: &mut Canvas, view: Rect) {
    let panel = a.panel;
    let list = a.found();
    let places = places(&list);
    a.side_total = places.last().map_or(0.0, |p| p.0 + p.1 + 12.0);
    a.side.to = a.side.to.min((a.side_total - view.h).max(0.0));
    c.scrolled(view, a.side.at.clamp(0.0, 14.0), (a.side_total - view.h - a.side.at).clamp(0.0, 18.0), |c| {
        if list.is_empty() {
            a.kit.line(c, panel.x + 22.0, view.y + 20.0, NAV - 40.0, "Nothing found", 13.0, Weight::Regular, FAINT);
        }
        for (f, (y, h)) in list.iter().zip(places) {
            let r = rect(panel.x + 10.0, view.y - a.side.at + y, NAV - 20.0, h);
            if let Found::Part(t) = f {
                a.kit.line(c, panel.x + 22.0, r.bottom() - 11.0, NAV - 40.0, t, 11.5, Weight::Medium, FAINT);
                continue;
            }
            let chosen = a.chosen.as_ref() == Some(f);
            let hover = over(a, r, view);
            if chosen {
                a.skin.mark(c, r, 8.0, a.kit.accent);
            } else if hover {
                c.fill_round(r, 8.0, HOVER);
            }
            let (mid, color) = (r.y + h / 2.0, if chosen || hover { TEXT } else { MUTED });
            let wide = r.w - 43.0;
            match f {
                Found::Page(n) => {
                    let (name, glyph, color, on) = nav_face(a, *n);
                    let k = if on { 1.0 } else { 0.4 };
                    match a.face.clone().filter(|_| *n == Nav::Setup) {
                        Some(p) => c.picture(&p, rect(r.x + 9.0, r.y + 4.5, 18.0, 18.0), 4.0),
                        None => a.kit.glyphs.draw(c, glyph, r.x + 10.0, r.y + 6.0, 16.0, color.fade(k)),
                    }
                    a.kit.line(c, r.x + 35.0, mid, wide, name, 13.5, Weight::Medium, TEXT.fade(k));
                }
                Found::Row(_, t) => {
                    a.kit.line(c, r.x + 35.0, mid, wide, t, 13.0, Weight::Regular, color);
                }
                Found::Key(_, t, keys) => {
                    let key = a.kit.right(c, r.right() - 9.0, mid, 70.0, keys, 11.5, Weight::Medium, FAINT);
                    a.kit.line(c, r.x + 35.0, mid, wide - key - 8.0, t, 13.0, Weight::Regular, color);
                }
                Found::Guide(..) => {
                    a.kit.line(c, r.x + 35.0, mid, wide, "How it works", 13.0, Weight::Regular, color);
                }
                Found::Try(t) => {
                    a.kit.glyphs.draw(c, Glyph::Text, r.x + 11.0, mid - 7.0, 14.0, FAINT);
                    a.kit.line(c, r.x + 35.0, mid, wide, t, 13.0, Weight::Regular, color);
                }
                Found::Part(_) => {}
            }
            a.hits.push((r, view, Hit::Found(f.clone())));
        }
    });
    bar(a, c, Scrolls::Side, split(a) - 6.0, view, a.side.at, a.side_total);
}
