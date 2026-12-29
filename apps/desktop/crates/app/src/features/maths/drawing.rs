//! The large drawing, which takes the place of the list, and what moves it.

use super::graph::{self, Plot};
use crate::item::Act;
use crate::launcher::{App, Hit, Over, act};
use crate::launcher::view::PAGE;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::TEXT;
use host::{Host, Key, Mods};
use paint::canvas::{Canvas, Color, Fill, rect};
use paint::glass::Glass;

/// How tall it is for its width.
pub const SHAPE: f64 = PAGE.h as f64 / PAGE.w as f64;

/// The drawing there is to be seen, if any.
fn seen(a: &mut App) -> Option<&mut Plot> {
    let on = a.graphing() && !a.field.text.trim().is_empty();
    a.features.maths.plot.as_mut().filter(|_| on)
}

/// Keep the drawing to what is typed. What is half written keeps the last one.
pub fn typed(a: &mut App, text: &str) {
    let plot = &mut a.features.maths.plot;
    if plot.as_ref().is_some_and(|p| p.text == text) {
        return;
    }
    if let Some(p) = Plot::of(text, SHAPE) {
        *plot = Some(p);
    } else if text.is_empty() {
        *plot = None;
    }
}

pub fn draw(a: &mut App, c: &mut Canvas) -> bool {
    let Some(p) = seen(a).cloned() else { return false };
    c.fill_round(PAGE, 13.0, Color(0x30000000));
    a.hits.push((PAGE, Hit::Plot));
    let (w, n) = (38.0, 4.0);
    let pill = rect(PAGE.right() - 14.0 - w * n - 8.0, PAGE.bottom() - 14.0 - 38.0, w * n + 8.0, 38.0);
    let mouse = a.mouse.filter(|m| !pill.contains(m.0, m.1) && matches!(a.over, Over::None));
    graph::draw(&mut a.kit, c, PAGE, &p, mouse, false);
    graph::legend(&mut a.kit, c, PAGE.x + 14.0, PAGE.y + 14.0, &p);
    c.stroke_round(PAGE, 13.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));
    c.glass(pill, &Glass { shadow: 10.0, ..Glass::PILL });
    a.hits.push((pill, Hit::Solid));
    for (i, (g, act)) in [(Glyph::Minimize, Act::Zoom(-1)), (Glyph::Plus, Act::Zoom(1)), (Glyph::Restart, Act::Zoom(0)), (Glyph::Copy, Act::CopyGraph(p.text.clone()))].into_iter().enumerate() {
        let r = rect(pill.x + 4.0 + i as f32 * w, pill.y, w, 38.0);
        let on = a.mouse.is_some_and(|m| r.contains(m.0, m.1));
        if on {
            c.fill_round(rect(r.x + 3.0, r.y + 3.0, 32.0, 32.0), 16.0, Color(0x20ffffff));
        }
        a.kit.glyphs.center(c, g, r, 17.0, if on { TEXT } else { Color(0xd0f0f2f6) });
        a.hits.push((r, Hit::Do(a.doings.len())));
        a.doings.push(act);
    }
    true
}

/// The wheel zooms, around the pointer.
pub fn wheel(a: &mut App, x: f32, y: f32, dy: f32, smooth: bool) -> bool {
    let Some(p) = seen(a) else { return false };
    if PAGE.contains(x, y) {
        let by = (-dy as f64 * if smooth { 0.006 } else { 0.012 }).exp();
        graph::zoom(p, by, x - PAGE.x - PAGE.w / 2.0, y - PAGE.y - PAGE.h / 2.0);
        a.dirty = true;
    }
    true
}

/// Move it by so many pixels.
pub fn drag(a: &mut App, dx: f32, dy: f32) {
    if let Some(p) = seen(a) {
        graph::drag(p, dx, dy);
        a.dirty = true;
    }
}

/// The arrows size it, and with Ctrl move it.
pub fn key(a: &mut App, key: Key, letter: char, mods: Mods, host: &mut dyn Host) -> bool {
    if seen(a).is_none() {
        return false;
    }
    match key {
        Key::Up if mods.ctrl => drag(a, 0.0, 60.0),
        Key::Down if mods.ctrl => drag(a, 0.0, -60.0),
        Key::Left if mods.ctrl => drag(a, 60.0, 0.0),
        Key::Right if mods.ctrl => drag(a, -60.0, 0.0),
        Key::Up => act::run(a, Act::Zoom(1), host),
        Key::Down => act::run(a, Act::Zoom(-1), host),
        Key::Char(_) if mods.ctrl && letter == '0' => act::run(a, Act::Zoom(0), host),
        _ => return false,
    }
    true
}

/// In, out, or back to the start.
pub fn zoom(a: &mut App, way: i32) {
    let Some(p) = &mut a.features.maths.plot else { return };
    match way {
        0 => p.view = engine::maths::plot::fit(&p.curves, SHAPE),
        w => graph::zoom(p, if w > 0 { 1.4 } else { 1.0 / 1.4 }, 0.0, 0.0),
    }
    a.dirty = true;
}
