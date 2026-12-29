//! Drawing functions.

use crate::launcher::view::PAGE;
use crate::ui::kit::{FAINT, Kit, MUTED, TEXT};
use engine::maths::plot::{self, Curve, Kind, Mark, View};
use paint::canvas::{Canvas, Color, Rect, rect};
use paint::glass::Glass;
use paint::path::{Poly, Stroke, outline, pt, rasterize};
use paint::text::Weight;
use std::f64::consts::PI;

/// Functions, read, and the part of them in view.
#[derive(Clone)]
pub struct Plot {
    pub text: String,
    pub curves: Vec<Curve>,
    pub view: View,
}

impl Plot {
    pub fn of(text: &str, shape: f64) -> Option<Plot> {
        let curves = plot::read_all(text)?;
        let view = plot::fit(&curves, shape);
        Some(Plot { text: text.into(), curves, view })
    }

    /// About what it takes to keep it.
    pub fn bytes(&self) -> usize {
        self.text.capacity() + self.curves.capacity() * size_of::<Curve>()
    }
}

pub const COLORS: [Color; 6] = [Color::rgb(0x5b9dff), Color::rgb(0xff5d8f), Color::rgb(0x34c77b), Color::rgb(0xf5a623), Color::rgb(0xb388ff), Color::rgb(0x2dd4bf)];

/// Move what is in view by so many pixels of the large drawing.
pub fn drag(p: &mut Plot, dx: f32, dy: f32) {
    let k = 2.0 * p.view.reach / PAGE.w as f64;
    p.view.x -= dx as f64 * k;
    p.view.y += dy as f64 * k;
}

/// Zoom, keeping still what is `x` and `y` pixels from the middle.
pub fn zoom(p: &mut Plot, by: f64, x: f32, y: f32) {
    let old = p.view.reach;
    p.view.reach = (old / by).clamp(1e-7, 1e7);
    let k = 2.0 * (old - p.view.reach) / PAGE.w as f64;
    p.view.x += x as f64 * k;
    p.view.y -= y as f64 * k;
}

/// A number no longer than the grid needs.
fn number(v: f64, step: f64) -> String {
    if v.abs() >= 1e6 || (v != 0.0 && v.abs() < 1e-5) {
        return format!("{v:.2e}");
    }
    let places = (-(step.log10() + 1e-9).floor()).clamp(0.0, 8.0) as usize;
    let s = format!("{v:.places$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    s.replace('-', "−")
}

/// A multiple of π, such as "3π/2".
fn angle(v: f64) -> Option<String> {
    let q = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0].into_iter().find(|q| (v / PI * q - (v / PI * q).round()).abs() < 1e-6)?;
    let n = (v / PI * q).round() as i64;
    let top = match n.abs() {
        0 => return Some("0".into()),
        1 => "π".to_string(),
        n => format!("{n}π"),
    };
    let sign = if n < 0 { "−" } else { "" };
    Some(if q == 1.0 { format!("{sign}{top}") } else { format!("{sign}{top}/{q}") })
}

pub fn exact(v: f64) -> String {
    let v = if v.abs() < 1e-9 { 0.0 } else { v };
    let s = if v != 0.0 && (v.abs() >= 1e7 || v.abs() < 1e-4) { format!("{v:.3e}") } else { format!("{v:.4}") };
    let s = if s.contains('.') && !s.contains('e') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    s.replace('-', "−")
}

pub fn draw(kit: &mut Kit, c: &mut Canvas, r: Rect, p: &Plot, mouse: Option<(f32, f32)>, small: bool) {
    let v = &p.view;
    let k = r.w as f64 / (2.0 * v.reach);
    let to = |x: f64, y: f64| (r.x + r.w / 2.0 + ((x - v.x) * k) as f32, r.y + r.h / 2.0 - ((y - v.y) * k) as f32);
    let up = v.reach * (r.h / r.w) as f64;
    let turns = plot::angular(&p.curves);
    c.clipped(r, |c| {
        // The grid, then the axes over it.
        let (sx, sy) = (plot::step(v.reach, r.w as f64, turns), plot::step(v.reach, r.w as f64, false));
        let (ox, oy) = to(0.0, 0.0);
        let (line, axis) = (Color(0x10ffffff), Color(0x4cffffff));
        let ticks = |from: f64, to: f64, s: f64| ((from / s).ceil() as i64..=(to / s).floor() as i64).map(move |i| i as f64 * s).take(60);
        for x in ticks(v.x - v.reach, v.x + v.reach, sx) {
            c.fill_rect(rect(to(x, 0.0).0.round(), r.y, 1.0, r.h), line);
        }
        for y in ticks(v.y - up, v.y + up, sy) {
            c.fill_rect(rect(r.x, to(0.0, y).1.round(), r.w, 1.0), line);
        }
        c.fill_rect(rect(ox.round(), r.y, 1.0, r.h), axis);
        c.fill_rect(rect(r.x, oy.round(), r.w, 1.0), axis);

        let (dw, dh) = ((r.w * c.scale) as f64, (r.h * c.scale) as f64);
        let (px, py) = (r.x * c.scale, r.y * c.scale);
        for (i, curve) in p.curves.iter().enumerate() {
            let lines: Vec<Poly> = curve.lines(v, dw, dh).into_iter().map(|l| Poly { pts: l.into_iter().map(|q| pt(q.0 + px, q.1 + py)).collect(), closed: false }).collect();
            let m = rasterize(&outline(&lines, if small { 2.0 } else { 2.4 } * c.scale, Stroke::ROUND), false, c.w, c.h);
            c.draw_mask(&m, COLORS[i % COLORS.len()]);
        }

        // Numbers stay in view when the axes are not.
        let size = if small { 10.0 } else { 11.0 };
        let ly = (oy + 11.0).clamp(r.y + 10.0, r.bottom() - 11.0);
        for x in ticks(v.x - v.reach, v.x + v.reach, sx).filter(|x| x.abs() > sx / 2.0) {
            let t = if turns { angle(x) } else { None }.unwrap_or_else(|| number(x, sx));
            let w = kit.fonts.width(&t, size, Weight::Regular);
            kit.line(c, to(x, 0.0).0 - w / 2.0, ly, 90.0, &t, size, Weight::Regular, FAINT);
        }
        for y in ticks(v.y - up, v.y + up, sy).filter(|y| y.abs() > sy / 2.0) {
            let t = number(y, sy);
            let w = kit.fonts.width(&t, size, Weight::Regular);
            let x = (ox - w - 7.0).clamp(r.x + 7.0, r.right() - w - 7.0);
            kit.line(c, x, to(0.0, y).1, 90.0, &t, size, Weight::Regular, FAINT);
        }

        let marks = plot::marks(&p.curves, v, up);
        for (i, _, x, y) in marks.iter().take(60) {
            let (x, y) = to(*x, *y);
            let s = if small { 3.0 } else { 4.0 };
            c.fill_round(rect(x - s, y - s, s * 2.0, s * 2.0), s, Color::rgb(0x16181d));
            c.stroke_round(rect(x - s, y - s, s * 2.0, s * 2.0), s, 1.8, COLORS[i % COLORS.len()]);
        }
        if let Some((mx, my)) = mouse.filter(|m| r.contains(m.0, m.1)) {
            follow(kit, c, r, p, &marks, (mx, my), &to);
        }
    });
}

/// What the functions are where the pointer is.
fn follow(kit: &mut Kit, c: &mut Canvas, r: Rect, p: &Plot, marks: &[(usize, Mark, f64, f64)], m: (f32, f32), to: &dyn Fn(f64, f64) -> (f32, f32)) {
    let v = &p.view;
    let x = v.x + ((m.0 - r.x - r.w / 2.0) as f64) * 2.0 * v.reach / r.w as f64;
    let mut lines: Vec<(Option<usize>, String)> = Vec::new();
    // A marked place close by is worth more than any other.
    let near = marks.iter().map(|k| (to(k.2, k.3), k)).filter(|(q, _)| (q.0 - m.0).hypot(q.1 - m.1) < 12.0).min_by(|a, b| (a.0.0 - m.0).hypot(a.0.1 - m.1).total_cmp(&(b.0.0 - m.0).hypot(b.0.1 - m.1)));
    if let Some((q, (i, kind, x, y))) = near {
        let name = match kind {
            Mark::Zero => "Zero",
            Mark::Top => "Highest here",
            Mark::Bottom => "Lowest here",
            Mark::Cross => "Crossing",
        };
        c.fill_round(rect(q.0 - 4.0, q.1 - 4.0, 8.0, 8.0), 4.0, COLORS[i % COLORS.len()]);
        lines.push((None, name.into()));
        lines.push((Some(*i), format!("{}, {}", exact(*x), exact(*y))));
    } else {
        let of: Vec<(usize, f64)> = p.curves.iter().enumerate().filter(|c| matches!(c.1.kind, Kind::Of(_))).map(|(i, c)| (i, c.at(x))).filter(|c| c.1.is_finite()).collect();
        if of.is_empty() {
            let y = v.y - ((m.1 - r.y - r.h / 2.0) as f64) * 2.0 * v.reach / r.w as f64;
            lines.push((None, format!("{}, {}", exact(x), exact(y))));
        } else {
            c.fill_rect(rect(m.0.round(), r.y, 1.0, r.h), Color(0x30ffffff));
            lines.push((None, format!("x = {}", exact(x))));
        }
        for (i, y) in of {
            let q = to(x, y);
            c.fill_round(rect(q.0 - 4.5, q.1 - 4.5, 9.0, 9.0), 4.5, Color::WHITE);
            c.fill_round(rect(q.0 - 3.0, q.1 - 3.0, 6.0, 6.0), 3.0, COLORS[i % COLORS.len()]);
            lines.push((Some(i), exact(y)));
        }
    }
    let w = lines.iter().map(|l| kit.fonts.width(&l.1, 12.5, Weight::Medium) + if l.0.is_some() { 15.0 } else { 0.0 }).fold(0.0, f32::max) + 24.0;
    let h = lines.len() as f32 * 19.0 + 12.0;
    let x = if m.0 + 16.0 + w > r.right() { m.0 - 14.0 - w } else { m.0 + 16.0 };
    let y = (m.1 - h - 10.0).clamp(r.y + 6.0, (r.bottom() - h - 6.0).max(r.y + 6.0));
    let b = rect(x, y, w, h);
    c.glass(b, &Glass { radius: 10.0, shadow: 8.0, ..Glass::PILL });
    c.fill_round(b, 10.0, Color(0x60101216));
    for (n, (i, t)) in lines.iter().enumerate() {
        let y = b.y + 15.5 + n as f32 * 19.0;
        let mut x = b.x + 12.0;
        if let Some(i) = i {
            c.fill_round(rect(x, y - 4.0, 8.0, 8.0), 4.0, COLORS[i % COLORS.len()]);
            x += 15.0;
        }
        kit.line(c, x, y, w, t, 12.5, Weight::Medium, if i.is_some() { TEXT } else { MUTED });
    }
}

/// Which colour is which function.
pub fn legend(kit: &mut Kit, c: &mut Canvas, x: f32, y: f32, p: &Plot) {
    let w = p.curves.iter().map(|k| kit.fonts.width(&k.label, 13.0, Weight::Medium)).fold(0.0, f32::max).min(320.0) + 42.0;
    let h = p.curves.len() as f32 * 22.0 + 10.0;
    let r = rect(x, y, w, h);
    let round = (h / 2.0).min(14.0);
    c.glass(r, &Glass { radius: round, shadow: 8.0, ..Glass::PILL });
    for (i, k) in p.curves.iter().enumerate() {
        let y = r.y + 16.0 + i as f32 * 22.0;
        c.fill_round(rect(r.x + 13.0, y - 4.5, 9.0, 9.0), 4.5, COLORS[i % COLORS.len()]);
        kit.line(c, r.x + 29.0, y, 320.0, &k.label, 13.0, Weight::Medium, TEXT);
    }
}

/// The drawing as a picture file, on a ground of its own.
pub fn picture(kit: &mut Kit, p: &Plot) -> Vec<u8> {
    let r = rect(0.0, 0.0, PAGE.w, PAGE.h);
    let (w, h) = ((r.w * 2.0) as usize, (r.h * 2.0) as usize);
    let mut px = vec![0; w * h];
    let mut c = Canvas::new(&mut px, w, h, 2.0);
    c.fill_rect(r, Color::rgb(0x16181d));
    draw(kit, &mut c, r, p, None, false);
    legend(kit, &mut c, 14.0, 14.0, p);
    paint::png::encode(w, h, &px)
}
