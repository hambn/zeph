//! The panel beside the list, and the folder shown in it.

use super::{BAR, LIST, PAD, SIDE, TALL, TOP, WIDE};
use crate::item::{Act, Action, Art, Details, Icon, What, action};
use crate::launcher::{App, Browser, Hit, hero, rows};
use crate::tools::playing;
use crate::ui::{art, doc, marks};
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{CARD, FAINT, HOVER, MUTED, TEXT};
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::text::Weight;

pub const INSIDE_COLUMNS: usize = 5;
pub(super) const INSIDE_CELL: f32 = 82.0;

pub(super) const INSIDE_VIEW: f32 = INSIDE_CELL * 3.0;

pub fn show_inside(b: &mut Browser) {
    let y = (b.at / INSIDE_COLUMNS) as f32 * INSIDE_CELL;
    b.scroll = b.scroll.min(y).max(y + INSIDE_CELL - INSIDE_VIEW);
}

pub(super) fn details(a: &mut App, c: &mut Canvas) {
    let Some(d) = a.details.clone() else { return };
    let down = hero::room(a);
    let p = rect(SIDE + PAD + LIST + PAD, TOP + BAR + down, WIDE - LIST - PAD * 3.0, TALL - BAR - PAD - down);
    // The card above shows it large already.
    let bare = down > 0.0 && matches!(a.list.rows.get(a.list.sel).map(|r| &r.what), Some(What::Clock(_) | What::Translate(..)));
    c.fill_round(p, 13.0, CARD);
    c.stroke_round(p, 13.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));
    let (x, w) = (p.x + 18.0, p.w - 36.0);
    let bottom = p.bottom() - 12.0;
    if let Art::Doc(doc) = &d.art {
        const ACT: f32 = 38.0;
        // What it can do stays at the foot while the text moves.
        let shown = if d.acts.len() > 2 { 1 } else { d.acts.len() };
        let rows = shown + (d.acts.len() > 2) as usize;
        let foot = if rows > 0 { rows as f32 * ACT + 8.0 } else { 0.0 };
        doc::draw(a, c, doc, rect(x, p.y + 14.0, w, bottom - p.y - 14.0 - foot));
        let mut y = bottom - rows as f32 * ACT + 2.0;
        for (i, act) in d.acts.iter().take(shown).enumerate() {
            act_row(a, c, rect(x - 6.0, y, w + 12.0, ACT - 2.0), act, Hit::Act(i), i == 0);
            y += ACT;
        }
        if rows > shown {
            let all = action(Glyph::Stack, format!("{} more", d.acts.len() - shown), "Ctrl+K", Act::Say(String::new()));
            act_row(a, c, rect(x - 6.0, y, w + 12.0, ACT - 2.0), &all, Hit::More, false);
        }
        return;
    }
    let files = matches!(d.art, Art::Files);
    let sought = marks::sought(a);
    let mut y = if files {
        inside(a, c, &d, rect(p.x, p.y, p.w, 0.0));
        p.y + 58.0 + INSIDE_VIEW + 8.0
    } else if bare {
        p.y + 14.0
    } else {
        art::draw(a, c, &d, p, p.y + 22.0)
    };
    if !files && !bare && !d.title.is_empty() {
        let lines = a.kit.fonts.wrap(&d.title, 19.0, Weight::Bold, w, 2);
        for (l, m) in lines.iter().zip(marks::of(&sought, &lines)) {
            let wide = a.kit.fonts.width(l, 19.0, Weight::Bold);
            a.kit.put(c, x + (w - wide) / 2.0, y + 12.0, l, 19.0, Weight::Bold, TEXT, &m);
            y += 25.0;
        }
    }
    // Actions come first in importance: they get their space before the rest.
    const ACT: f32 = 38.0;
    let least = d.acts.len().min(3) as f32 * ACT;
    if !files && !d.about.is_empty() {
        let room = ((bottom - y - least - d.facts.len() as f32 * 26.0 - 50.0) / 19.0).clamp(1.0, 4.0) as usize;
        y += 2.0;
        let lines = a.kit.fonts.wrap(&d.about, 13.5, Weight::Regular, w - 20.0, room);
        for (l, m) in lines.iter().zip(marks::of(&sought, &lines)) {
            let wide = a.kit.fonts.width(l, 13.5, Weight::Regular);
            a.kit.put(c, x + (w - wide) / 2.0, y + 9.5, l, 13.5, Weight::Regular, MUTED, &m);
            y += 19.0;
        }
    }
    if let Art::Player(i) = &d.art {
        y = playing::panel::progress(a, c, *i, x, w, y);
    }
    y += 10.0;
    for (i, (k, v)) in d.facts.iter().enumerate() {
        if y + 26.0 > bottom - least {
            break;
        }
        let r = rect(x - 6.0, y, w + 12.0, 26.0);
        if a.pointer.at.is_some_and(|m| r.contains(m.0, m.1)) {
            c.fill_round(r, 7.0, HOVER);
        }
        a.pointer.hits.push((r, Hit::Fact(i)));
        let kw = a.kit.line(c, x + 4.0, y + 13.0, 160.0, k, 13.0, Weight::Regular, FAINT);
        let v = [a.kit.fonts.fit(v, 13.0, Weight::Regular, w - kw - 28.0)];
        let wide = a.kit.fonts.width(&v[0], 13.0, Weight::Regular);
        a.kit.put(c, x + w - 4.0 - wide, y + 13.0, &v[0], 13.0, Weight::Regular, Color(0xd8f4f5f7), &marks::of(&sought, &v)[0]);
        y += 26.0;
    }
    if !d.tags.is_empty() && y + 34.0 < bottom - least {
        y += 4.0;
        let widths: Vec<f32> = d.tags.iter().map(|t| a.kit.fonts.width(&t.1, 12.5, Weight::Medium) + 38.0).collect();
        // As many as fit in one line.
        let mut total = -6.0;
        let widths: Vec<f32> = widths.into_iter().take_while(|t| { total += t + 6.0; total <= w + 8.0 }).collect();
        let total: f32 = widths.iter().map(|w| w + 6.0).sum::<f32>() - 6.0;
        let mut tx = if d.facts.is_empty() { p.x + (p.w - total) / 2.0 } else { x };
        for (t, tw) in d.tags.iter().zip(widths) {
            let r = rect(tx, y, tw, 28.0);
            let hover = t.2.is_some() && a.pointer.at.is_some_and(|m| r.contains(m.0, m.1));
            c.fill_round(r, 14.0, Color(if hover { 0x28ffffff } else { 0x12ffffff }));
            if let Some(act) = &t.2 {
                a.pointer.hits.push((r, Hit::Do(a.pointer.doings.len())));
                a.pointer.doings.push(act.clone());
            }
            a.kit.glyphs.draw(c, t.0, r.x + 10.0, r.y + 6.5, 15.0, MUTED);
            a.kit.line(c, r.x + 29.0, r.y + 14.0, tw, &t.1, 12.5, Weight::Medium, Color(0xd8f4f5f7));
            tx += tw + 6.0;
        }
        y += 34.0;
    }
    y += 6.0;
    let fit = (((bottom - y + 4.0) / ACT) as usize).min(6);
    let more = d.acts.len() > fit;
    let shown = if more { fit.saturating_sub(1) } else { d.acts.len() };
    for (i, act) in d.acts.iter().take(shown).enumerate() {
        act_row(a, c, rect(x - 6.0, y, w + 12.0, ACT - 2.0), act, Hit::Act(i), i == 0);
        y += ACT;
    }
    if more && fit > 0 {
        let r = rect(x - 6.0, y, w + 12.0, ACT - 2.0);
        let all = action(Glyph::Stack, format!("{} more", d.acts.len() - shown), "Ctrl+K", Act::Say(String::new()));
        act_row(a, c, r, &all, Hit::More, false);
    }
}

fn act_row(a: &mut App, c: &mut Canvas, r: Rect, act: &Action, hit: Hit, first: bool) {
    let hover = a.pointer.at.is_some_and(|m| r.contains(m.0, m.1));
    let y = r.y + r.h / 2.0;
    if first {
        let k = a.kit.accent;
        let (t, b) = (k.mix(Color::WHITE, if hover { 0.16 } else { 0.07 }), k.mix(Color::BLACK, if hover { 0.0 } else { 0.12 }));
        c.fill_round(r, 9.0, Fill::Down(t, b));
        c.stroke_round(r, 9.0, 1.0, Fill::Down(Color(0x40ffffff), Color(0x10ffffff)));
    } else if hover {
        c.fill_round(r, 9.0, HOVER);
    }
    let color = if first { Color::WHITE } else { TEXT };
    match &act.icon {
        Some(i) => a.kit.icon(c, i, rect(r.x + 11.0, y - 10.0, 20.0, 20.0)),
        None => a.kit.glyphs.draw(c, act.glyph, r.x + 12.0, y - 9.0, 18.0, if first { Color::WHITE } else { MUTED }),
    }
    let end = if act.key.is_empty() { r.right() - 8.0 } else { a.kit.keys(c, r.right() - 9.0, y, act.key, if first { Color(0xe8ffffff) } else { MUTED }) };
    a.kit.line(c, r.x + 41.0, y, end - r.x - 47.0, &act.name, 13.8, Weight::Medium, color);
    a.pointer.hits.push((r, hit));
}

/// A folder's contents, as a grid to pick from.
pub(super) fn inside(a: &mut App, c: &mut Canvas, d: &Details, p: Rect) {
    let Some(b) = a.browser.clone() else { return };
    let icon = Icon::Theme(rows::folder_icons(&b.dir));
    let mut x = p.x + 16.0;
    if b.dir != b.root {
        let r = rect(x - 4.0, p.y + 15.0, 28.0, 28.0);
        if a.pointer.at.is_some_and(|m| r.contains(m.0, m.1)) {
            c.fill_round(r, 8.0, HOVER);
        }
        a.kit.glyphs.center(c, Glyph::Back, r, 18.0, MUTED);
        a.pointer.hits.push((r, Hit::BrowseUp));
        x += 28.0;
    }
    a.kit.icon(c, &icon, rect(x, p.y + 13.0, 32.0, 32.0));
    let n = b.picked.len();
    let count = if n > 0 { format!("{n} selected") } else { format!("{} item{}", b.items.len(), if b.items.len() == 1 { "" } else { "s" }) };
    let cw = a.kit.fonts.width(&count, 12.0, Weight::Medium) + 20.0;
    let r = rect(p.right() - 16.0 - cw, p.y + 17.0, cw, 24.0);
    c.fill_round(r, 12.0, if n > 0 { a.kit.accent.fade(0.35) } else { Color(0x10ffffff) });
    a.kit.middle(c, r, &count, 12.0, Weight::Medium, if n > 0 { TEXT } else { MUTED });
    a.kit.line(c, x + 42.0, p.y + 21.0, r.x - x - 52.0, &d.title, 14.5, Weight::Bold, TEXT);
    a.kit.line(c, x + 42.0, p.y + 38.0, r.x - x - 52.0, &d.about, 11.5, Weight::Regular, FAINT);

    let v = rect(p.x + 8.0, p.y + 56.0, p.w - 16.0, INSIDE_VIEW);
    let cw = v.w / INSIDE_COLUMNS as f32;
    let total = b.items.len().div_ceil(INSIDE_COLUMNS) as f32 * INSIDE_CELL;
    let below = (total - v.h - b.scroll).clamp(0.0, 20.0);
    c.scrolled(v, b.scroll.min(14.0), below, |c| {
        for (i, it) in b.items.iter().enumerate() {
            let r = rect(v.x + (i % INSIDE_COLUMNS) as f32 * cw, v.y + (i / INSIDE_COLUMNS) as f32 * INSIDE_CELL - b.scroll, cw, INSIDE_CELL);
            if r.bottom() < v.y {
                continue;
            }
            if r.y > v.bottom() {
                break;
            }
            let cell = r.inset(2.0);
            let picked = b.picked.contains(&i);
            if picked {
                c.fill_round(cell, 9.0, a.kit.accent.fade(0.34));
            } else if a.pointer.at.is_some_and(|m| r.contains(m.0, m.1)) {
                c.fill_round(cell, 9.0, HOVER);
            }
            if b.focus && i == b.at {
                c.stroke_round(cell, 9.0, 1.5, a.kit.accent.mix(Color::WHITE, 0.3));
            }
            let icon = rows::file_row(it.clone()).icon;
            a.kit.icon(c, &icon, rect(r.x + (cw - 40.0) / 2.0, r.y + 9.0, 40.0, 40.0));
            a.kit.middle(c, rect(r.x + 5.0, r.y + 53.0, cw - 10.0, 18.0), &it.name, 11.0, Weight::Regular, Color(0xd8f4f5f7));
            a.pointer.hits.push((r.intersect(&v), Hit::Inside(i)));
        }
    });
    if b.items.is_empty() {
        a.kit.middle(c, v, "This folder is empty", 13.5, Weight::Regular, FAINT);
    }
}
