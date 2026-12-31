//! The pictures at the top of the details panel. Each draws from `y` down
//! and gives back where it ended.

use crate::item::*;
use crate::launcher::{App, Hit, view};
use crate::tools::{colours, emoji, maths, playing};
use crate::ui::kit::{MUTED, TEXT};
use crate::ui::marks;
use paint::canvas::{Canvas, Color, Rect, rect};
use paint::text::Weight;

pub(crate) fn over(a: &App, r: Rect) -> bool {
    a.pointer.at.is_some_and(|m| r.contains(m.0, m.1))
}

/// What a click here does, for things that are neither rows nor actions.
pub(crate) fn does(a: &mut App, r: Rect, act: Act) {
    a.pointer.hits.push((r, Hit::Do(a.pointer.doings.len())));
    a.pointer.doings.push(act);
}

fn icon(a: &mut App, c: &mut Canvas, i: &Icon, p: Rect, y: f32) -> f32 {
    a.kit.icon(c, i, rect(p.x + (p.w - 76.0) / 2.0, y, 76.0, 76.0));
    y + 90.0
}

/// A picture in the middle, with a little depth.
fn framed(c: &mut Canvas, i: &paint::picture::Picture, p: Rect, y: f32) -> f32 {
    let (iw, ih) = (i.w as f32 / c.scale, i.h as f32 / c.scale);
    // Small pictures keep the space they need, no more.
    let r = rect(p.x + (p.w - iw) / 2.0, y - 4.0, iw, ih);
    c.shadow(r, 9.0, 14.0, 4.0, Color(0x60000000));
    c.picture(i, r, 9.0);
    c.stroke_round(r, 9.0, 1.0, Color(0x20ffffff));
    y + ih + 12.0
}

/// A file's picture, which can be looked at closely.
fn photo(a: &mut App, c: &mut Canvas, path: &str, i: &std::rc::Rc<paint::Picture>, p: Rect, y: f32) -> f32 {
    let (iw, ih) = (i.w as f32 / c.scale, i.h as f32 / c.scale);
    let r = rect(p.x + (p.w - iw) / 2.0, y - 4.0, iw, ih);
    a.pointer.hits.push((r, Hit::Photo));
    if !a.view_beside(path, i, r) {
        framed(c, i, p, y);
        view::sign(a, c, path, r);
    }
    y + ih + 12.0
}

/// `p` is the panel.
pub fn draw(a: &mut App, c: &mut Canvas, d: &Details, p: Rect, y: f32) -> f32 {
    let (x, w) = (p.x + 18.0, p.w - 36.0);
    match &d.art {
        Art::Icon(i) => icon(a, c, i, p, y),
        Art::Stack(i) => {
            a.kit.fan(c, i, rect(p.x + (p.w - 76.0) / 2.0, y, 76.0, 76.0));
            y + 90.0
        }
        Art::Doc(_) => y,
        Art::Photo(path) => {
            let ph = 210.0;
            match a.kit.pics.photo(&mut a.kit.work, path, (w * c.scale) as usize, (ph * c.scale) as usize) {
                (Some(i), _) => photo(a, c, path, &i, p, y),
                (None, true) => icon(a, c, &Icon::Theme(engine::mime::icons_of(path)), p, y),
                (None, false) => y + ph + 12.0,
            }
        }
        Art::Window(id, i) => match a.kit.pics.kept(&format!("window:{id}")) {
            Some(shot) => framed(c, &shot, p, y),
            None => icon(a, c, i, p, y),
        },
        // Rows and columns, between brackets.
        Art::Big(t) if t.contains('\u{2003}') || t.contains('\n') => {
            let cells: Vec<Vec<&str>> = t.lines().map(|l| l.split('\u{2003}').collect()).collect();
            let columns = cells.iter().map(Vec::len).max().unwrap_or(1);
            let mut size: f32 = 27.0;
            let wide = loop {
                let v: Vec<f32> = (0..columns).map(|j| cells.iter().filter_map(|l| l.get(j)).map(|s| a.kit.fonts.width(s, size, Weight::Regular)).fold(0.0, f32::max)).collect();
                if size <= 9.0 || v.iter().sum::<f32>() + size * 0.9 * columns as f32 <= w - 20.0 && size * 1.45 * cells.len() as f32 <= 190.0 {
                    break v;
                }
                size -= 1.0;
            };
            let (gap, step) = (size * 0.9, size * 1.45);
            let all = wide.iter().sum::<f32>() + gap * (columns - 1) as f32;
            let r = rect(x + (w - all) / 2.0 - 13.0, y + 4.0, all + 26.0, step * cells.len() as f32 + 4.0);
            for (i, l) in cells.iter().enumerate() {
                let mut to = r.x + 13.0;
                for (s, cw) in l.iter().zip(&wide) {
                    let own = a.kit.fonts.width(s, size, Weight::Regular);
                    to += cw;
                    a.kit.line(c, to - own, r.y + 2.0 + step * (i as f32 + 0.5), own + 4.0, s, size, Weight::Regular, TEXT);
                    to += gap;
                }
            }
            for left in [r.x, r.right() - 6.0] {
                let edge = if left == r.x { left } else { r.right() - 1.5 };
                c.fill_rect(rect(edge, r.y, 1.5, r.h), MUTED);
                c.fill_rect(rect(left, r.y, 6.0, 1.5), MUTED);
                c.fill_rect(rect(left, r.bottom() - 1.5, 6.0, 1.5), MUTED);
            }
            r.bottom() + 14.0
        }
        Art::Big(t) => {
            let mut size: f32 = 40.0;
            while size > 20.0 && a.kit.fonts.width(t, size, Weight::Light) > w {
                size -= 2.0;
            }
            let mut y = y + 10.0;
            for l in a.kit.fonts.wrap(t, size, Weight::Light, w, if size <= 20.0 { 5 } else { 1 }) {
                a.kit.middle(c, rect(x, y, w, size * 1.3), &l, size, Weight::Light, TEXT);
                y += size * 1.35;
            }
            y + 8.0
        }
        Art::Text(t, code) => {
            let r = rect(x, y - 6.0, w, 196.0);
            c.fill_round(r, 9.0, Color(0x38000000));
            let (weight, size, step) = if *code { (Weight::Mono, 11.5, 16.5) } else { (Weight::Regular, 14.0, 21.0) };
            let sought = marks::sought(a);
            c.scrolled(r, 0.0, 30.0, |c| {
                let n = (r.h / step) as usize + 1;
                let lines = if *code { t.lines().take(n).map(String::from).collect() } else { a.kit.fonts.wrap(t, size, weight, w - 24.0, n) };
                let marks = marks::of(&sought, &lines);
                for (i, (l, m)) in lines.iter().zip(&marks).enumerate() {
                    a.kit.marked(c, r.x + 12.0, r.y + 16.0 + i as f32 * step, w - 24.0, l, size, weight, Color(0xd0f4f5f7), m);
                }
            });
            y + 204.0
        }
        Art::Graph(q) => {
            let r = rect(x, y - 6.0, w, (w * 0.62).round());
            c.fill_round(r, 10.0, Color(0x38000000));
            if let Some(g) = a.tools.maths.small.clone().filter(|g| g.text == *q) {
                maths::graph::draw(&mut a.kit, c, r, &g, None, true);
                maths::graph::legend(&mut a.kit, c, r.x + 9.0, r.y + 9.0, &g);
            }
            c.stroke_round(r, 10.0, 1.0, Color(0x18ffffff));
            y + r.h + 4.0
        }
        Art::Emoji(i) => emoji::panel::picture(a, c, *i, p, y),
        Art::Color(k) => colours::panel::picture(a, c, *k, rect(x, y, w, 0.0)),
        Art::Player(i) => playing::panel::cover(a, c, *i, p, y),
        Art::Files => y,
    }
}

