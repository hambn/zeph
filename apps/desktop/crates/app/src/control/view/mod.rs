//! How Zeph Settings looks.

mod below;
mod controls;
mod head;
mod over;
mod page;
mod side;
mod store;
pub use side::{nav_face, show_found, show_nav};

use crate::control::*;
use crate::here::FRAMED;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{self, LINE, MUTED, TEXT, thumb};
use crate::ui::spring::Spring;
use head::{HEAD, guide, head};
use host::{Frame, Part, Shape};
use over::{ask, edits, options, toast};
use page::page;
use paint::canvas::{Canvas, Color, Rect, rect};
use side::{NAV_TOP, side};

const SIDE: f32 = 40.0;
const TOP: f32 = 24.0;
const BELOW: f32 = 48.0;
const WIDE: f32 = 920.0;
const TALL: f32 = 660.0;
const NAV: f32 = 226.0;
/// How far outside the window its edges can still be pulled.
const GRAB: f32 = 8.0;
/// The smallest the window gets.
const LEAST: (f32, f32) = (780.0, 500.0);
/// How wide the settings get; a wider window has room beside them.
const WIDEST: f32 = 860.0;
const GAP: f32 = 24.0;
const PAD: f32 = 16.0;

pub const SURFACE: (u32, u32) = ((WIDE + SIDE * 2.0) as u32, (TOP + TALL + BELOW) as u32);
pub const FULL: Shape = Shape { x: SIDE, y: TOP, w: WIDE, h: TALL, radius: 18.0 };
/// The glass as the window first opens.
pub const PANEL: Rect = rect(SIDE, TOP, WIDE, TALL);
const RED: Color = Color::rgb(0xe5484d);
const WARN: Color = Color::rgb(0xffb454);

/// How the window can change its size.
pub fn sizing() -> host::Sizing {
    // Room for the shadow and the edges, unless the desktop draws them.
    let margin = if FRAMED { [0; 4] } else { [SIDE, TOP, SIDE, BELOW].map(|m| m as u32) };
    host::Sizing { margin, min: (LEAST.0 as u32, LEAST.1 as u32), grab: GRAB as u32 }
}

fn round(a: &ControlApp) -> f32 {
    if a.full { 0.0 } else { a.skin.radius }
}

pub fn glass(a: &ControlApp) -> Vec<Shape> {
    let p = a.panel;
    vec![Shape { x: p.x, y: p.y, w: p.w, h: p.h, radius: round(a) }]
}

/// Where the left side ends.
pub fn split(a: &ControlApp) -> f32 {
    a.panel.x + NAV
}

pub fn side_view(a: &ControlApp) -> Rect {
    rect(a.panel.x, a.panel.y + NAV_TOP, NAV, a.panel.h - NAV_TOP)
}

pub fn page_view(a: &ControlApp) -> Rect {
    rect(split(a), a.panel.y + HEAD, a.panel.w - NAV, a.panel.h - HEAD)
}

/// Where the settings stand in a page: from the left, and how wide.
fn column(a: &ControlApp) -> (f32, f32) {
    let view = page_view(a);
    let w = (view.w - 56.0).min(WIDEST);
    (view.x + ((view.w - w) / 2.0).floor(), w)
}

/// The buttons in the corner: close, larger and smaller, from the right.
fn corner(panel: Rect, i: usize) -> Rect {
    rect(panel.right() - 32.0 - i as f32 * 28.0, panel.y + 6.0, 24.0, 24.0)
}

/// Where the button is that fills the screen.
pub fn larger(a: &ControlApp) -> Shape {
    let r = corner(a.panel, 1);
    Shape { x: r.x, y: r.y, w: r.w, h: r.h, radius: 12.0 }
}

/// Paint it. Returns the parts that look different from the frame before.
pub fn draw(a: &mut ControlApp, f: Frame) -> Vec<Part> {
    a.kit.pics.begin(true);
    kit::paint(a, |a| &mut a.kit, f, all)
}

fn all(a: &mut ControlApp, c: &mut Canvas) {
    a.hits.clear();
    c.clear();
    let (panel, round) = (a.panel, round(a));
    a.skin.body(c, panel, round, if a.full { (0.0, 0.0) } else { (34.0, 12.0) });
    c.clipped(rect(panel.x, panel.y, NAV, panel.h), |c| c.fill_exact(panel, round, Color(if a.skin.look.light { 0x0c000000 } else { 0x24000000 })));
    c.fill_rect(rect(split(a), panel.y + 1.0, 1.0, panel.h - 2.0), LINE);
    a.hits.push((panel, panel, Hit::Solid));
    a.hits.push((rect(panel.x, panel.y, panel.w, NAV_TOP), panel, Hit::Grip));

    side(a, c);
    match a.read() {
        Some((m, doc)) => guide(a, c, m, &doc),
        None if a.at == Nav::Browse => store::draw(a, c),
        None => page(a, c),
    }
    head(a, c);
    let larger = if a.maximized { Glyph::Restore } else { Glyph::Maximize };
    for (i, (glyph, hit)) in [(Glyph::Close, Hit::Close), (larger, Hit::Maximize), (Glyph::Minimize, Hit::Minimize)].into_iter().enumerate() {
        let r = corner(panel, i);
        let hover = over(a, r, panel);
        c.fill_round(r, 12.0, Color(if hover { 0x2cffffff } else { 0x14ffffff }));
        a.kit.glyphs.center(c, glyph, r, 13.0, if hover { TEXT } else { MUTED });
        a.hits.push((r, panel, hit));
    }
    if !a.full {
        a.skin.edge(c, panel, round, a.kit.accent, 1.0);
        edges(a);
    }

    let before = a.hits.len();
    match a.shade.clone() {
        Some(Menu::Pick(p, s)) => options(a, c, p, s),
        Some(Menu::Ask(t, yes, d)) => ask(a, c, &t, yes, !matches!(d, Do::UseKey(..))),
        Some(Menu::Edit(s)) => edits(a, c, s),
        None => {}
    }
    if a.menu.is_none() {
        a.hits.truncate(before);
    }
    if let Some(f) = a.focus.clone() {
        if let Some((r, view, _)) = a.hits.iter().find(|h| h.2 == f).cloned() {
            c.clipped(view, |c| c.stroke_round(r.inset(-3.0), 9.0, 2.0, a.kit.accent.mix(Color::WHITE, 0.25)));
        }
    }
    // What is held down shows it, as long as the pointer stays on it.
    if let Some((h, _)) = a.pressed.clone() {
        if let Some((r, view, _)) = a.hits.iter().rev().find(|x| x.2 == h).cloned() {
            if a.mouse.is_some_and(|(x, y)| r.contains(x, y) && view.contains(x, y)) {
                c.clipped(view, |c| c.fill_round(r, (r.h / 2.0).min(if r.h <= 24.0 { 12.0 } else { 8.0 }), Color(0x30000000)));
            }
        }
    }
    toast(a, c);
}

/// What the window is called, for the panel and the list of windows.
pub fn title(a: &ControlApp) -> String {
    match a.at {
        Nav::Setup => "Zeph".into(),
        n => format!("{} — Zeph", nav_face(a, n).0),
    }
}

/// A scrollbar at `x` that can be taken hold of.
fn bar(a: &mut ControlApp, c: &mut Canvas, which: Scrolls, x: f32, view: Rect, at: f32, total: f32) {
    if total <= view.h + 0.5 {
        return;
    }
    let track = rect(x - 9.0, view.y, 14.0, view.h);
    let held = matches!(a.drag, Some(Drag::Bar(w, _)) if w == which);
    let near = held || over(a, track, view);
    let (y, h) = thumb(view, at, total);
    let w = if near { 7.0 } else { 3.0 };
    c.fill_round(rect(x + 3.0 - w, y, w, h), w / 2.0, Color(if held { 0x9cffffff } else if near { 0x80ffffff } else { 0x38ffffff }));
    a.hits.push((track, view, Hit::Bar(which)));
}

/// The thin strips along the sides, and the corners, that can be pulled.
fn edges(a: &mut ControlApp) {
    let p = a.panel;
    // The window and the room around it that still counts as its edge.
    let o = rect(p.x - GRAB, p.y - GRAB, p.w + 2.0 * GRAB, p.h + 2.0 * GRAB);
    const THIN: f32 = GRAB + 5.0;
    const CORNER: f32 = GRAB + 14.0;
    for (r, e) in [
        (rect(o.x, o.y, o.w, THIN), 1),
        (rect(o.x, o.bottom() - THIN, o.w, THIN), 2),
        (rect(o.x, o.y, THIN, o.h), 4),
        (rect(o.right() - THIN, o.y, THIN, o.h), 8),
        (rect(o.x, o.y, CORNER, CORNER), 5),
        // The close button sits in this corner: around it, over and beside.
        (rect(p.right() - 18.0, o.y, 18.0 + GRAB, GRAB + 6.0), 9),
        (rect(p.right() - 8.0, o.y, GRAB + 8.0, GRAB + 18.0), 9),
        (rect(o.x, o.bottom() - CORNER, CORNER, CORNER), 6),
        (rect(o.right() - CORNER, o.bottom() - CORNER, CORNER, CORNER), 10),
    ] {
        a.hits.push((r, o, Hit::Edge(e)));
    }
}

/// Whether the pointer is on this, with nothing in front of it.
fn over(a: &ControlApp, r: Rect, view: Rect) -> bool {
    // While something is held, only that lights up.
    let free = a.drag.is_none() && a.pressed.as_ref().is_none_or(|p| p.1 == r);
    free && a.menu.is_none() && a.mouse.is_some_and(|(x, y)| r.contains(x, y) && view.contains(x, y))
}

/// The value of a named thing on its way to `to`.
fn turn(a: &mut ControlApp, name: &str, to: f32) -> f32 {
    let s = a.turns.entry(name.to_string()).or_insert_with(|| Spring::new(to, 30.0));
    if s.to != to {
        s.to = to;
        if !a.animate {
            s.jump(to);
        }
        a.dirty = true;
    }
    s.at
}

