//! How the page is drawn.

use super::{ALL_W, HIGH};
use crate::item::{Icon, What};
use crate::launcher::{App, Hit};
use crate::launcher::view::{self, Cell};
use crate::tools::playing;
use crate::ui::kit::{FAINT, MUTED, TEXT, card};
use paint::canvas::{Canvas, Color, Rect, rect};
use paint::text::Weight;

pub fn draw(a: &mut App, c: &mut Canvas) {
    let o = view::origin();
    let p = a.list.parts;
    if let Some(r) = p.side() {
        card(c, rect(o.x + r.x, o.y, r.w, r.h));
    }
    for (i, t) in a.list.heads.clone() {
        let s = a.list.spots[i].r;
        a.kit.line(c, o.x + s.x + if i < p.recent { 12.0 } else { 8.0 }, o.y + s.y - 14.0, 300.0, &t, 12.0, Weight::Medium, FAINT);
    }
    for i in p.recent + p.tiles..p.recent + p.tiles + p.cards {
        let s = a.list.spots[i].r;
        c.fill_round(rect(o.x + s.x, o.y + s.y, s.w, s.h), 11.0, Color(0x0cffffff));
    }
    if !a.list.rows.is_empty() {
        let kind = a.list.spots.get(a.list.sel).map_or(Cell::Line, |s| s.kind);
        let r = rect(o.x + a.list.sel_x.at, o.y + a.list.sel_y.at, a.list.sel_w.at, a.list.sel_h.at);
        a.skin.mark(c, if kind == Cell::Card { r } else { r.inset(1.0) }, if kind == Cell::Button { 19.0 } else { 11.0 }, a.kit.accent);
    }
    for i in 0..a.list.rows.len() {
        let s = a.list.spots[i];
        let r = rect(o.x + s.r.x, o.y + s.r.y, s.r.w, s.r.h);
        match s.kind {
            Cell::Tile => {
                a.kit.icon(c, &a.list.rows[i].icon, rect(r.x + (r.w - p.icon) / 2.0, r.y + if p.names { 13.0 } else { 15.0 }, p.icon, p.icon));
                let color = if i == a.list.sel { TEXT } else { Color(0xd8f4f5f7) };
                if p.names {
                    a.kit.middle(c, rect(r.x + 6.0, r.y + p.icon + 21.0, r.w - 12.0, 20.0), &a.list.rows[i].title, 12.5, Weight::Regular, color);
                } else if i == a.list.sel {
                    // The only name there is stands where the title is.
                    a.kit.right(c, o.x + p.side().map_or(ALL_W, |s| s.right()) - 18.0, o.y + 20.0, 220.0, &a.list.rows[i].title, 12.5, Weight::Regular, MUTED);
                }
                a.pointer.hits.push((r, Hit::Row(i)));
            }
            Cell::Card => idea_card(a, c, i, r),
            Cell::Button => {
                let Icon::Line(g, _) = a.list.rows[i].icon else { continue };
                a.kit.glyphs.center(c, g, r, 20.0, if i == a.list.sel { TEXT } else { Color(0xb8f0f2f6) });
                a.pointer.hits.push((r, Hit::Row(i)));
            }
            _ => view::row(a, c, i, r, rect(o.x, o.y, ALL_W, HIGH)),
        }
    }
    // Buttons say what they do while chosen.
    if let Some(i) = Some(a.list.sel).filter(|i| a.list.spots.get(*i).is_some_and(|s| s.kind == Cell::Button)) {
        let first = a.list.spots[p.recent + p.tiles + p.cards].r;
        let at = if p.across() { (o.x + ALL_W - 6.0, o.y + first.y - 10.0) } else { (o.x + first.x - 12.0, o.y + first.y + first.h / 2.0) };
        a.kit.right(c, at.0, at.1, 160.0, &a.list.rows[i].title, 13.0, Weight::Regular, MUTED);
    }
}

fn idea_card(a: &mut App, c: &mut Canvas, i: usize, r: Rect) {
    let row = a.list.rows[i].clone();
    let y = r.y + r.h / 2.0;
    a.pointer.hits.push((r, Hit::Row(i)));
    let mut right = r.right() - 12.0;
    let big = !matches!(row.icon, Icon::Line(..));
    let s = if big { 36.0 } else { 26.0 };
    a.kit.icon(c, &row.icon, rect(r.x + 8.0 + (36.0 - s) / 2.0, y - s / 2.0, s, s));
    if let What::Player(n) = row.what {
        right = playing::list::buttons(a, c, n, y, right);
    }
    let x = r.x + 54.0;
    a.kit.line(c, x, y - 8.5, right - x, &row.title, 14.0, Weight::Medium, TEXT);
    a.kit.line(c, x, y + 9.5, right - x, &row.note, 12.0, Weight::Regular, FAINT);
}
