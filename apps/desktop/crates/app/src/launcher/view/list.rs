//! The list: where its rows are, how it scrolls, and how it is drawn.

use super::{BAR, HEAD, LIST, PAD, ROW, SIDE, TABS, TALL, TOP, WIDE, grid};
use super::details::{INSIDE_CELL, INSIDE_COLUMNS, INSIDE_VIEW};
use crate::item::{Icon, Mode, What};
use crate::launcher::{App, Hit, hero, home};
use crate::tools;
use crate::ui::{doc, marks};
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{CHOSEN, FAINT, HOVER, MUTED, TEXT, scroll_bar};
use paint::canvas::{Canvas, Color, Rect, rect};
use paint::text::Weight;
use std::time::{Duration, Instant};

/// How a row is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cell {
    Line,
    Emoji,
    Tile,
    Card,
    Button,
}

#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub r: Rect,
    pub kind: Cell,
}

/// Settle where every row goes.
pub fn arrange(a: &mut App) {
    if a.is_home() {
        return home::arrange(a);
    }
    let (n, h, kind) = tools::of(a.mode).and_then(|f| f.grid()).unwrap_or((1, ROW, Cell::Line));
    let w = LIST / n as f32;
    a.list.spots.clear();
    let (mut y, mut col) = (4.0, 0);
    let mut heads = a.list.heads.iter().peekable();
    // What the card above says already is not said again.
    let told = matches!((&a.hero, a.list.rows.first().map(|r| &r.what)), (Some(_), Some(What::Clock(_))));
    for i in 0..a.list.rows.len() {
        if i == 0 && told {
            a.list.spots.push(Spot { r: rect(0.0, y, LIST, 0.0), kind });
            continue;
        }
        if col == n {
            (y, col) = (y + h, 0);
        }
        if heads.next_if(|x| x.0 == i).is_some() {
            y += if col > 0 { h } else { 0.0 } + HEAD;
            col = 0;
        }
        a.list.spots.push(Spot { r: rect(col as f32 * w, y, w, h), kind });
        col += 1;
    }
    a.list.total = y + h + PAD;
}

fn list_rect(a: &App) -> Rect {
    let top = TOP + BAR + if a.tabs.is_empty() { 0.0 } else { TABS } + hero::room(a);
    rect(SIDE + PAD, top, LIST, TOP + TALL - top)
}

/// Bring the selected row into view and send the highlight there.
pub fn place_selection(a: &mut App, jump: bool) {
    let Some(r) = a.list.spots.get(a.list.sel).map(|s| s.r) else { return };
    let (y, h) = (r.y, r.h);
    (a.list.sel_x.to, a.list.sel_y.to, a.list.sel_w.to, a.list.sel_h.to) = (r.x, r.y, r.w, r.h);
    if !a.is_home() {
        let view = list_rect(a).h;
        let head = a.list.heads.iter().any(|h| h.0 == a.list.sel);
        let top = if head { y - HEAD } else { y } - 6.0;
        let most = (a.list.total - view).max(0.0);
        if top < a.list.scroll.to || y < ROW {
            a.list.scroll.to = if y < ROW { 0.0 } else { top.max(0.0) };
        } else if y + h + 12.0 > a.list.scroll.to + view {
            a.list.scroll.to = y + h + 12.0 - view;
        }
        a.list.scroll.to = a.list.scroll.to.min(most);
        show_bar(a);
    }
    if jump {
        for s in [&mut a.list.sel_x, &mut a.list.sel_y, &mut a.list.sel_w, &mut a.list.sel_h] {
            s.jump(s.to);
        }
    }
}

fn show_bar(a: &mut App) {
    if a.list.scroll.moving() {
        a.list.bar_until = Some(Instant::now() + Duration::from_millis(900));
    }
}

pub fn wheel(a: &mut App, dy: f32, smooth: bool) {
    let (x, y) = a.pointer.at.unwrap_or((0.0, 0.0));
    if a.wheel_viewer((x, y), dy, smooth) {
        return;
    }
    if tools::ALL.iter().any(|f| f.wheel(a, (x, y), dy, smooth)) {
        return;
    }
    if doc::wheel(a, x, y, dy, smooth) {
        return;
    }
    if let Some(b) = a.browser.as_mut().filter(|_| x > SIDE + PAD + LIST) {
        let rows = b.items.len().div_ceil(INSIDE_COLUMNS) as f32;
        b.scroll = (b.scroll + dy * if smooth { 1.0 } else { 4.0 }).clamp(0.0, (rows * INSIDE_CELL - INSIDE_VIEW).max(0.0));
        a.dirty = true;
        return;
    }
    if a.is_home() || !list_rect(a).contains(x, y) {
        return;
    }
    let most = (a.list.total - list_rect(a).h).max(0.0);
    a.list.scroll.to = (a.list.scroll.to + dy * if smooth { 1.0 } else { 5.0 }).clamp(0.0, most);
    if smooth {
        a.list.scroll.jump(a.list.scroll.to);
    }
    a.list.bar_until = Some(Instant::now() + Duration::from_millis(900));
    a.dirty = true;
}

pub(super) fn empty(a: &mut App, c: &mut Canvas) {
    let r = rect(SIDE, TOP + BAR, WIDE, TALL - BAR);
    let typed = !a.field.text.trim().is_empty();
    let (g, what) = a.mode.about().map_or((Glyph::Search, ""), |m| (m.glyph, m.what));
    let own = tools::of(a.mode).and_then(|f| f.empty(a, typed));
    let t = own.unwrap_or(if typed || a.tab > 0 || !a.filters.is_empty() { "Nothing found" } else { what });
    a.kit.glyphs.draw(c, g, r.x + r.w / 2.0 - 26.0, r.y + r.h / 2.0 - 66.0, 52.0, FAINT);
    a.kit.middle(c, rect(r.x, r.y + r.h / 2.0, r.w, 24.0), t, 15.0, Weight::Regular, MUTED);
}

pub(super) fn tabs(a: &mut App, c: &mut Canvas) {
    let names = a.tabs.clone();
    let view = rect(SIDE + PAD, TOP + BAR, LIST, TABS);
    // Slide so that the chosen one shows.
    let tool = tools::of(a.mode);
    let drawn = |i: usize| tool.and_then(|f| f.tab_sign(i));
    let widths: Vec<f32> = names.iter().enumerate().map(|(i, n)| if drawn(i).is_some() { 34.5 } else { a.kit.fonts.width(n, 12.5, Weight::Medium) + 22.0 }).collect();
    let marks: Vec<Option<Glyph>> = (0..names.len()).map(drawn).collect();
    let before: f32 = widths[..a.tab].iter().map(|w| w + 4.0).sum();
    let total: f32 = widths.iter().map(|w| w + 4.0).sum();
    let off = (before - view.w * 0.4).clamp(0.0, (total - view.w).max(0.0));
    c.clipped(view, |c| {
        let mut x = view.x - off;
        for (i, n) in names.iter().enumerate() {
            let r = rect(x, view.y + 4.0, widths[i], 28.0);
            let seen = r.intersect(&view);
            let hover = a.pointer.at.is_some_and(|m| seen.contains(m.0, m.1));
            let color = if i == a.tab || hover { TEXT } else { MUTED };
            // Those cut off by an edge fade, to say that there is more.
            c.faded((seen.w.max(0.0) / r.w).powi(2), |c| {
                if i == a.tab || hover {
                    c.fill_round(r, 14.0, if i == a.tab { CHOSEN } else { HOVER });
                }
                match marks[i] {
                    Some(g) => a.kit.glyphs.center(c, g, r, 18.0, color),
                    None => a.kit.middle(c, r, n, 12.5, Weight::Medium, color),
                }
            });
            a.pointer.hits.push((r.intersect(&view), Hit::Tab(i)));
            x += widths[i] + 4.0;
        }
    });
}

pub(super) fn list(a: &mut App, c: &mut Canvas) {
    let v = list_rect(a);
    let at = a.list.scroll.at;
    let total = a.list.total;
    let below = (total - v.h - at).clamp(0.0, 26.0);
    c.scrolled(v, at.min(18.0), below, |c| {
        let grid = grid(a);
        let y = v.y - at + a.list.sel_y.at;
        let quiet = a.browser.as_ref().is_some_and(|b| b.focus);
        let (r, round) = (rect(v.x + a.list.sel_x.at, y + 1.0, a.list.sel_w.at, (a.list.sel_h.at - 2.0).max(0.0)), if grid { 12.0 } else { 10.0 });
        if quiet { c.fill_round(r, round, HOVER) } else { a.skin.mark(c, r, round, a.kit.accent) }
        for n in 0..a.list.heads.len() {
            let y = v.y - at + a.list.spots[a.list.heads[n].0].r.y - HEAD;
            if y + HEAD > v.y && y < v.bottom() {
                a.kit.line(c, v.x + 12.0, y + HEAD / 2.0 + 2.0, 300.0, &a.list.heads[n].1, 12.0, Weight::Medium, FAINT);
            }
        }
        let first = a.list.spots.partition_point(|s| s.r.bottom() < at);
        for i in first..a.list.rows.len() {
            let s = a.list.spots[i].r;
            let (w, h) = (s.w, s.h);
            let r = rect(v.x + s.x, v.y - at + s.y, w, h);
            if h == 0.0 {
                continue;
            }
            if r.y > v.bottom() {
                break;
            }
            if grid {
                a.kit.icon(c, &a.list.rows[i].icon, rect(r.x + (w - 36.0) / 2.0, r.y + (h - 36.0) / 2.0, 36.0, 36.0));
                a.pointer.hits.push((r.intersect(&v), Hit::Row(i)));
            } else {
                row(a, c, i, r, v);
            }
        }
    });
    let k = a.list.bar_until.map_or(0.0, |t| (t.saturating_duration_since(a.kit.now).as_millis() as f32 / 250.0).min(1.0));
    scroll_bar(c, v.right() + 3.0, v, at, total, k);
}

pub fn row(a: &mut App, c: &mut Canvas, i: usize, r: Rect, view: Rect) {
    let y = r.y + r.h / 2.0;
    let picked = a.is_picked(i);
    if picked {
        c.fill_round(rect(r.x, r.y + 1.0, r.w, r.h - 2.0), 10.0, a.kit.accent.fade(0.30));
    }
    a.kit.icon(c, &a.list.rows[i].icon, rect(r.x + 10.0, y - 14.0, 28.0, 28.0));
    if picked {
        let b = rect(r.x + 27.0, y + 2.0, 15.0, 15.0);
        c.fill_round(b, 7.5, a.kit.accent);
        a.kit.glyphs.center(c, Glyph::Check, b, 11.0, Color::WHITE);
    }
    let x = r.x + 50.0;
    let mut right = r.right() - 12.0;
    a.pointer.hits.push((r.intersect(&view), Hit::Row(i)));
    if i == a.list.sel && a.openers.len() > 1 && !a.is_home() {
        // The applications that open it, the one to be used marked.
        for k in (0..a.openers.len()).rev() {
            right -= 26.0;
            let b = rect(right, y - 13.0, 26.0, 26.0);
            if a.opener.unwrap_or(0) == k {
                c.fill_round(b, 7.0, if a.opener.is_some() { a.kit.accent } else { Color(0x24ffffff) });
            } else if a.pointer.at.is_some_and(|m| b.contains(m.0, m.1)) {
                c.fill_round(b, 7.0, HOVER);
            }
            let icon = Icon::Theme(vec![a.world.apps[a.openers[k]].icon.clone()]);
            a.kit.icon(c, &icon, b.inset(4.0));
            a.pointer.hits.push((b, Hit::Opener(k)));
        }
        right -= 10.0;
    } else if a.mode == Mode::Help && !a.list.rows[i].side.is_empty() {
        let side = a.list.rows[i].side.clone();
        right = a.kit.keys(c, right, y, &side, MUTED) - 6.0;
    } else if !a.list.rows[i].side.is_empty() {
        right -= a.kit.right(c, right, y, 120.0, &a.list.rows[i].side, 12.0, Weight::Regular, FAINT) + 10.0;
    }
    let max = right - x;
    if a.list.rows[i].note.is_empty() {
        a.kit.line(c, x, y, max, &a.list.rows[i].title, 14.5, Weight::Medium, TEXT);
    } else {
        a.kit.line(c, x, y - 8.5, max, &a.list.rows[i].title, 14.0, Weight::Medium, TEXT);
        let r = &a.list.rows[i];
        let marks = if matches!(r.what, What::File(_)) { marks::of(a.field.text.trim(), std::slice::from_ref(&r.note)).remove(0) } else { Vec::new() };
        a.kit.marked(c, x, y + 9.5, max, &r.note, 12.0, Weight::Regular, FAINT, &marks);
    }
}
