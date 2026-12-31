//! How it all looks. Sizes are in logical pixels.

mod bar;
mod details;
mod list;
mod look;
mod over;
pub use bar::caret_at;
pub use details::{INSIDE_COLUMNS, show_inside};
pub use look::sign;
pub use list::{Cell, Spot, arrange, place_selection, row, wheel};
pub use over::over_rect;

use crate::launcher::{App, Hit, Over, hero, home};
use crate::tools;
use crate::ui::kit;
use crate::ui::morph::Morph;
use bar::bar;
use details::details;
use host::{Frame, Part, Shape};
use list::{empty, list, tabs};
use over::{choices, confirm, from, menu, toast};
use paint::canvas::{Canvas, Rect, rect};
use paint::glass::Glass;

const SIDE: f32 = 56.0;
/// As much as below, so that the glass is in the middle of its surface.
const TOP: f32 = 74.0;
const BELOW: f32 = 74.0;
pub const WIDE: f32 = 860.0;
pub const TALL: f32 = 560.0;
pub const BAR: f32 = 62.0;
const PAD: f32 = 10.0;
pub const LIST: f32 = 396.0;
pub const ROW: f32 = 44.0;
const HEAD: f32 = 30.0;
const TABS: f32 = 42.0;

/// Where a file is that is looked at closely, and its controls.
pub const ROOM: Rect = rect(SIDE + 16.0, TOP + BAR + 4.0, WIDE - 32.0, TALL - BAR - STRIP - 6.0);
const STRIP: f32 = 48.0;

pub const SURFACE: (u32, u32) = ((WIDE + SIDE * 2.0) as u32, (TOP + TALL + BELOW) as u32);
/// The largest the glass gets.
pub const FULL: Shape = Shape { x: SIDE, y: TOP, w: WIDE, h: TALL, radius: 18.0 };

/// What is below the tabs, for a tool that draws all of it.
pub const PAGE: Rect = rect(SIDE + PAD, TOP + BAR + TABS, WIDE - PAD * 2.0, TALL - BAR - TABS - PAD);

/// The whole panel as it is now.
fn panel(a: &App) -> Rect {
    rect(SIDE, TOP, WIDE, a.height.at.clamp(BAR, TALL + 20.0))
}

pub fn height(a: &App) -> f32 {
    if a.is_home() { home::height(a) } else { TALL }
}

/// Whether rows stand side by side.
pub fn grid(a: &App) -> bool {
    a.is_home() || tools::of(a.mode).is_some_and(|f| f.grid().is_some())
}

/// The top left of what is below the field.
pub fn origin() -> Rect {
    rect(SIDE + PAD, TOP + BAR, WIDE - PAD * 2.0, TALL - BAR - PAD)
}

pub fn middle() -> Rect {
    rect(SIDE + WIDE / 2.0 - 60.0, TOP + TALL / 2.0 - 20.0, 120.0, 40.0)
}

/// Where there is glass, for the desktop to blur.
pub fn glass(a: &App) -> Vec<Shape> {
    let p = panel(a);
    let mut v = vec![Shape { x: p.x, y: p.y, w: p.w, h: p.h, radius: a.skin.radius }];
    if !matches!(a.menu.shade, Over::None) {
        let m = over_rect(a, &a.menu.shade);
        if m.bottom() > p.bottom() {
            let m = Morph::at(from(a), m, Glass::MENU.radius, a.menu.grow.at);
            v.push(Shape { x: m.shape.x, y: m.shape.y, w: m.shape.w, h: m.shape.h, radius: a.skin.look.corner(m.radius, m.shape.w, m.shape.h) });
        }
    }
    v
}

/// Paint it. Returns the parts that look different from the frame before.
pub fn draw(a: &mut App, f: Frame) -> Vec<Part> {
    a.scale = f.scale;
    a.kit.pics.begin(a.first);
    a.first = false;
    kit::paint(a, |a| &mut a.kit, f, all)
}

fn all(a: &mut App, c: &mut Canvas) {
    a.pointer.hits.clear();
    a.pointer.doings.clear();
    c.clear();
    let p = panel(a);
    a.skin.panel(c, p, (46.0, 16.0));
    a.pointer.hits.push((p, Hit::Solid));

    let body = rect(p.x, p.y + BAR, p.w, p.h - BAR);
    // All of it is behind what is looked at.
    let hidden = a.viewer.as_ref().map_or(0.0, |v| v.grow.at);
    if hidden >= 1.0 {
    } else if a.is_home() {
        c.clipped(body, |c| c.faded(1.0 - hidden, |c| home::draw(a, c)));
    } else {
        c.clipped(body, |c| c.faded(1.0 - hidden, |c| {
            if !a.tabs.is_empty() {
                tabs(a, c);
            }
            if tools::of(a.mode).is_some_and(|f| f.draw(a, c)) {
                // The tool did all of it.
            } else if a.list.rows.is_empty() {
                empty(a, c);
            } else {
                if a.hero.is_some() {
                    hero::draw(a, c);
                }
                list(a, c);
                details(a, c);
            }
        }));
    }
    look::draw(a, c, body);
    bar(a, c, p);
    a.skin.rim(c, p, a.kit.accent);

    // A menu that closes is still drawn, but no longer there to be clicked.
    let open = !matches!(a.menu.over, Over::None);
    let below = a.pointer.hits.len();
    if open {
        a.menu.shade = a.menu.over.clone();
    }
    match a.menu.shade.clone() {
        Over::None => {}
        Over::Tools(s) => menu(a, c, s),
        Over::Actions(s, field) => choices(a, c, s, &field),
        Over::Confirm { ask, yes, .. } => confirm(a, c, p, &ask, yes),
    }
    if !open {
        a.pointer.hits.truncate(below);
    }
    toast(a, c, p);
}

