//! Reading what attributes hold: lengths, numbers, colours, styles.

use crate::canvas::Color;
use crate::path::{Matrix, number};

#[derive(Clone, Debug)]
pub(super) enum Paint {
    None,
    Color(Color),
    Link(String),
}

pub(super) fn length(v: &str, whole: f32) -> f32 {
    let mut i = 0;
    let v = v.trim();
    let n = number(v.as_bytes(), &mut i).unwrap_or(0.0);
    match &v[i..] {
        "%" => n * whole / 100.0,
        "pt" => n * 4.0 / 3.0,
        "mm" => n * 96.0 / 25.4,
        "cm" => n * 96.0 / 2.54,
        "in" => n * 96.0,
        _ => n,
    }
}

pub(super) fn declarations(s: &str) -> Vec<(String, String)> {
    s.split(';').filter_map(|d| d.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.replace("!important", "").trim().to_string())).collect()
}

pub(super) fn numbers(s: &str) -> Vec<f32> {
    let b = s.as_bytes();
    let (mut i, mut v) = (0, Vec::new());
    while i < b.len() {
        match number(b, &mut i) {
            Some(n) => v.push(n),
            None => i += 1,
        }
    }
    v
}

pub(super) fn transform(s: &str) -> Matrix {
    let mut m = Matrix::IDENTITY;
    for part in s.split(')') {
        let Some((name, args)) = part.split_once('(') else { continue };
        let a = numbers(args);
        let g = |i: usize| a.get(i).copied().unwrap_or(0.0);
        let t = match name.trim_matches(|c: char| !c.is_alphabetic()) {
            "matrix" if a.len() >= 6 => Matrix([a[0], a[1], a[2], a[3], a[4], a[5]]),
            "translate" => Matrix::translate(g(0), g(1)),
            "scale" => Matrix::scale(g(0), a.get(1).copied().unwrap_or(g(0))),
            "rotate" => {
                let (s, c) = g(0).to_radians().sin_cos();
                let r = Matrix([c, s, -s, c, 0.0, 0.0]);
                Matrix::translate(g(1), g(2)).then(&r).then(&Matrix::translate(-g(1), -g(2)))
            }
            "skewX" => Matrix([1.0, 0.0, g(0).to_radians().tan(), 1.0, 0.0, 0.0]),
            "skewY" => Matrix([1.0, g(0).to_radians().tan(), 0.0, 1.0, 0.0, 0.0]),
            _ => continue,
        };
        m = m.then(&t);
    }
    m
}

pub fn color(s: &str) -> Option<Color> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        let v = u32::from_str_radix(h, 16).ok()?;
        let wide = |v: u32| ((v >> 8 & 15) * 0x110000) | ((v >> 4 & 15) * 0x1100) | ((v & 15) * 0x11);
        return Some(match h.len() {
            3 => Color::rgb(wide(v)),
            4 => Color(wide(v >> 4) | ((v & 15) * 0x1100_0000)),
            6 => Color::rgb(v),
            8 => Color(v.rotate_right(8)),
            _ => return None,
        });
    }
    if s.starts_with("rgb") {
        let inner = &s[s.find('(')? + 1..];
        let v: Vec<f32> = inner
            .trim_end_matches(')')
            .split([',', ' ', '/'])
            .filter(|p| !p.is_empty())
            .enumerate()
            .map(|(i, p)| {
                let pct = p.trim().ends_with('%');
                let n = p.trim().trim_end_matches('%').parse::<f32>().unwrap_or(0.0);
                if pct { n * 2.55 } else if i == 3 { n * 255.0 } else { n }
            })
            .collect();
        return (v.len() >= 3).then(|| Color::from_channels([v[0], v[1], v[2], v.get(3).copied().unwrap_or(255.0)]));
    }
    Some(Color::rgb(match s.to_ascii_lowercase().as_str() {
        "black" => 0,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x008000,
        "lime" => 0x00ff00,
        "blue" => 0x0000ff,
        "yellow" => 0xffff00,
        "orange" => 0xffa500,
        "gray" | "grey" => 0x808080,
        "silver" => 0xc0c0c0,
        "darkgray" | "darkgrey" => 0xa9a9a9,
        "lightgray" | "lightgrey" => 0xd3d3d3,
        "purple" => 0x800080,
        "magenta" | "fuchsia" => 0xff00ff,
        "cyan" | "aqua" => 0x00ffff,
        "navy" => 0x000080,
        "teal" => 0x008080,
        "maroon" => 0x800000,
        "olive" => 0x808000,
        "pink" => 0xffc0cb,
        "brown" => 0xa52a2a,
        "gold" => 0xffd700,
        "tomato" => 0xff6347,
        "transparent" => return Some(Color::CLEAR),
        _ => return None,
    }))
}

pub(super) fn paint(v: &str, current: Color) -> Paint {
    let v = v.trim();
    if v == "none" {
        Paint::None
    } else if v == "currentColor" || v.starts_with("context") {
        Paint::Color(current)
    } else if let Some(r) = v.strip_prefix("url(") {
        Paint::Link(link(r).to_string())
    } else {
        color(v).map_or(Paint::Color(Color::BLACK), Paint::Color)
    }
}

pub(super) fn link(s: &str) -> &str {
    s.trim_start_matches("url(").split(')').next().unwrap_or("").trim_matches(['"', '\'', ' ']).trim_start_matches('#')
}

pub(super) fn ratio(v: &str) -> f32 {
    let v = v.trim();
    v.strip_suffix('%').map_or_else(|| v.parse().unwrap_or(1.0), |p| p.parse::<f32>().unwrap_or(100.0) / 100.0)
}
