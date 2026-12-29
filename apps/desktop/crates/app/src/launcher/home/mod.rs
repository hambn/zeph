//! The first page: what was used last at the left, what is likely wanted next
//! at the right, and the session in the corner.

mod corner;
mod draw;
mod ideas;
#[cfg(test)]
mod tests;
mod used;
pub use corner::buttons;
pub use draw::draw;
pub use used::name;

use crate::item::Mode;
use crate::launcher::{App, rows};
use crate::launcher::view::{self, Cell, Spot};
use crate::prefs;
use corner::corner;
use ideas::ideas;
use paint::canvas::{Rect, rect};
use used::{filling, listed, suggestions};

/// How many rows there are of each sort, in this order, and how they are laid
/// out.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Parts {
    /// The rows of the list, whatever it holds.
    pub recent: usize,
    pub tiles: usize,
    pub cards: usize,
    pub buttons: usize,
    way: Way,
    /// How many tiles are in a row, how high one is and its icon.
    columns: usize,
    tile: f32,
    pub icon: f32,
    /// What the titles take from each part.
    head: f32,
    names: bool,
    /// Where in the list a second title stands, and what it takes. Nought for none.
    second: (usize, f32),
    /// How tall it all is.
    high: f32,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
enum Way {
    #[default]
    Beside,
    Mirrored,
    Stacked,
}

impl Parts {
    /// The card behind the tiles, from the top left of the page.
    fn side(&self) -> Option<Rect> {
        if self.tiles + self.cards + self.buttons == 0 {
            return None;
        }
        Some(match self.way {
            _ if self.recent == 0 => rect(0.0, 0.0, ALL_W, self.high),
            Way::Beside => rect(ALL_W - SIDE_W, 0.0, SIDE_W, self.high),
            Way::Mirrored => rect(0.0, 0.0, SIDE_W, self.high),
            Way::Stacked => rect(0.0, 0.0, ALL_W, self.head + self.rows() as f32 * self.tile + 10.0),
        }).filter(|_| self.tiles > 0 || self.way != Way::Stacked || self.recent == 0)
    }

    fn rows(&self) -> usize {
        self.tiles.div_ceil(self.columns.max(1))
    }

    /// What is chosen when it opens: the first that is read.
    pub fn first(&self) -> usize {
        if self.tiles > 0 && self.way != Way::Beside { self.recent } else { 0 }
    }

    fn across(&self) -> bool {
        self.way == Way::Stacked && self.recent > 0
    }

    /// How far down its list row `i` is.
    fn down(&self, i: usize) -> f32 {
        i as f32 * view::ROW + if i >= self.second.0 { self.second.1 } else { 0.0 }
    }
}

const RECENT: usize = 10;
const CARD_H: f32 = 52.0;
const BUTTON: f32 = 38.0;
/// The panel beside the list.
const SIDE_W: f32 = 434.0;
const ALL_W: f32 = 840.0;
const HIGH: f32 = 488.0;

fn on(a: &App, key: &str) -> bool {
    prefs::on(&a.world.set, key)
}

fn get<'a>(a: &'a App, key: &str) -> &'a str {
    prefs::get(&a.world.set, key)
}

pub fn build(a: &App) -> (rows::List, Parts) {
    let mut p = Parts::default();
    let (mut out, mut heads): rows::List = Default::default();
    p.way = match get(a, "home.layout") {
        "Mirrored" => Way::Mirrored,
        "Stacked" => Way::Stacked,
        "Only the field" => return ((out, heads), p),
        _ => Way::Beside,
    };
    let titles = on(a, "home.heads");
    p.head = if titles { 34.0 } else { 8.0 };
    let between = if titles { 32.0 } else { 14.0 };
    // The list is still filled with what was never used.
    let mut filled = false;
    if on(a, "home.recent") {
        let most = get(a, "home.count").parse().unwrap_or(RECENT);
        let (title, v) = listed(a);
        out = v;
        out.truncate(most);
        if !on(a, "home.times") {
            out.iter_mut().for_each(|r| r.side.clear());
        }
        p.recent = out.len();
        if p.recent > 0 {
            heads.push((0, title.into()));
        }
        // Until enough was used, so that a new computer has its two columns too.
        if p.way != Way::Stacked && (title == "Recent" || out.is_empty()) {
            let room = most.min(if out.is_empty() { RECENT } else { RECENT - 1 }).saturating_sub(out.len());
            let (title, more) = filling(a, &out, room);
            if !more.is_empty() {
                filled = true;
                p.second = (out.len(), if out.is_empty() { 0.0 } else { between });
                heads.push((out.len(), title.into()));
                out.extend(more);
                p.recent = out.len();
            }
        }
    }
    let buttons = if a.world.has(Mode::Session) && on(a, "home.power") { corner(a) } else { Vec::new() };
    p.buttons = buttons.len();
    let ideas = if on(a, "home.ideas") { ideas(a, if p.across() && p.buttons > 0 { 2 } else { 3 }) } else { Vec::new() };
    p.cards = ideas.len();
    let foot = if p.buttons > 0 { BUTTON + 8.0 } else { 0.0 };
    // What is below the tiles.
    let below = if p.across() {
        let last: f32 = if p.cards > 0 { between + CARD_H } else { foot };
        10.0 + p.head + p.recent.div_ceil(2) as f32 * view::ROW + last
    } else {
        foot + if p.cards > 0 { between + p.cards as f32 * (CARD_H + 6.0) } else { 0.0 }
    };
    if on(a, "home.suggest") {
        let (columns, icon) = match get(a, "home.icons") {
            "Small" => (5, 34.0),
            "Large" => (3, 62.0),
            _ => (4, 44.0),
        };
        p.columns = columns * if p.recent > 0 && !p.across() { 1 } else { 2 };
        p.names = on(a, "home.names");
        p.icon = icon;
        p.tile = icon + if p.names { 52.0 } else { 30.0 };
        let room = ((HIGH - p.head - below) / p.tile).floor().max(1.0) as usize;
        // What stands at the very top of the list need not be here too, and
        // nothing of it while there is so little.
        let near = if filled { out.len() } else if p.way == Way::Beside { 4 } else { 0 };
        let near: Vec<String> = out.iter().take(near).map(|r| r.id.clone()).collect();
        let v = suggestions(a, &near, p.columns * room);
        p.tiles = v.len();
        if p.tiles > 0 {
            heads.push((out.len(), "Suggestions".into()));
        }
        out.extend(v);
    }
    if p.cards > 0 {
        heads.push((out.len(), if ideas.iter().any(|r| !r.id.starts_with("try:")) { "Right now".into() } else { "Try".into() }));
        out.extend(ideas);
    }
    out.extend(buttons);
    if !titles {
        heads.clear();
    }
    let tiles = p.rows() as f32 * p.tile + if p.tiles > 0 { p.head } else { 0.0 };
    let list = p.head + p.down(p.recent) + 14.0;
    p.high = (tiles + below + 8.0).max(if p.recent > 0 && !p.across() { list } else { 0.0 }).min(HIGH);
    // The usual page is always as tall, however full it is.
    if p.way == Way::Beside && !prefs::all().any(|x| x.key.starts_with("home.") && prefs::changed(&a.world.set, x.key)) {
        p.high = HIGH;
    }
    ((out, heads), p)
}

/// Settle where everything goes, from the top left of the page.
pub fn arrange(a: &mut App) {
    let p = a.list.parts;
    let mut v = Vec::with_capacity(a.list.rows.len());
    let side = p.side().unwrap_or(rect(0.0, 0.0, ALL_W, p.high));
    let (x, w) = (side.x + 10.0, side.w - 20.0);
    let tiles = if p.tiles > 0 { p.head + p.rows() as f32 * p.tile } else { 0.0 };
    // The list.
    let from = if p.across() { tiles + 10.0 + p.head } else { p.head };
    v.extend((0..p.recent).map(|i| {
        let r = match p.way {
            Way::Beside => rect(0.0, from + p.down(i), view::LIST, view::ROW),
            Way::Mirrored => rect(ALL_W - view::LIST, from + p.down(i), view::LIST, view::ROW),
            // Down the first column, then down the second.
            Way::Stacked => {
                let n = p.recent.div_ceil(2);
                rect((i / n) as f32 * (ALL_W / 2.0 + 4.0), from + (i % n) as f32 * view::ROW, ALL_W / 2.0 - 4.0, view::ROW)
            }
        };
        Spot { r, kind: Cell::Line }
    }));
    let cw = w / p.columns.max(1) as f32;
    v.extend((0..p.tiles).map(|i| Spot { r: rect(x + (i % p.columns) as f32 * cw, p.head + (i / p.columns) as f32 * p.tile, cw, p.tile), kind: Cell::Tile }));
    let buttons = p.buttons as f32 * (BUTTON + 4.0);
    if p.across() {
        let w = (ALL_W - if p.buttons > 0 { buttons + 12.0 } else { 0.0 } + 8.0) / p.cards.max(1) as f32;
        v.extend((0..p.cards).map(|i| Spot { r: rect(i as f32 * w, p.high - CARD_H, w - 8.0, CARD_H), kind: Cell::Card }));
    } else {
        let y = match (p.tiles > 0, p.head > 20.0) {
            (true, true) => tiles + 32.0,
            (true, false) => tiles + 14.0,
            _ => p.head,
        };
        v.extend((0..p.cards).map(|i| Spot { r: rect(x, y + i as f32 * (CARD_H + 6.0), w, CARD_H), kind: Cell::Card }));
    }
    let bx = if p.across() { ALL_W } else { x + w } - buttons + 4.0;
    v.extend((0..p.buttons).map(|i| Spot { r: rect(bx + i as f32 * (BUTTON + 4.0), p.high - 8.0 - BUTTON, BUTTON, BUTTON), kind: Cell::Button }));
    a.list.spots = v;
    a.list.total = 0.0;
}

/// How tall the page is: only the field when there is nothing to show.
pub fn height(a: &App) -> f32 {
    if a.list.rows.is_empty() { view::BAR } else { view::TALL - HIGH + a.list.parts.high }
}
