//! Where a page is drawn, and how one colour goes over another.

use crate::room::Room;
use paint::Picture;
use paint::path::Mask;
use std::ops::{Deref, DerefMut};

/// A part of the picture that is made, with colours multiplied by how much of
/// them is there.
pub struct Layer {
    pub x: i32,
    pub y: i32,
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
    _room: Room,
}

/// How much of each pixel is let through, counted as long as it is kept.
#[derive(Default)]
pub struct Cover {
    m: Mask,
    _room: Room,
}

impl Cover {
    /// Nothing at all when there is no room for it.
    pub fn of(m: Mask) -> Cover {
        Room::of(m.data.len()).map(|_room| Cover { m, _room }).unwrap_or_default()
    }

    /// Only what something else lets through as well.
    pub fn also(&mut self, k: impl Fn(i32, i32) -> u8) {
        let m = &mut self.m;
        for (y, row) in (m.y..).zip(m.data.chunks_exact_mut(m.w.max(1))) {
            for (x, d) in (m.x..).zip(row) {
                *d = both(*d, k(x, y));
            }
        }
    }

    /// All of an area.
    pub fn all(a: &Area) -> Cover {
        let Some(_room) = Room::of(a.w() * a.h()) else { return Cover::default() };
        Cover { m: Mask { x: a.x0, y: a.y0, w: a.w(), h: a.h(), data: vec![255; a.w() * a.h()] }, _room }
    }
}

impl Deref for Cover {
    type Target = Mask;
    fn deref(&self) -> &Mask {
        &self.m
    }
}

impl DerefMut for Cover {
    fn deref_mut(&mut self) -> &mut Mask {
        &mut self.m
    }
}

/// From where to where, the ends left out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Area {
    pub fn and(&self, o: &Area) -> Area {
        let (x0, y0) = (self.x0.max(o.x0), self.y0.max(o.y0));
        Area { x0, y0, x1: self.x1.min(o.x1).max(x0), y1: self.y1.min(o.y1).max(y0) }
    }

    pub fn empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub fn w(&self) -> usize {
        (self.x1 - self.x0).max(0) as usize
    }

    pub fn h(&self) -> usize {
        (self.y1 - self.y0).max(0) as usize
    }

    pub fn holds(&self, o: &Area) -> bool {
        o.x0 >= self.x0 && o.y0 >= self.y0 && o.x1 <= self.x1 && o.y1 <= self.y1
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Blend {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    Dodge,
    Burn,
    Hard,
    Soft,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl Blend {
    pub fn named(n: &str) -> Blend {
        match n {
            "Multiply" => Blend::Multiply,
            "Screen" => Blend::Screen,
            "Overlay" => Blend::Overlay,
            "Darken" => Blend::Darken,
            "Lighten" => Blend::Lighten,
            "ColorDodge" => Blend::Dodge,
            "ColorBurn" => Blend::Burn,
            "HardLight" => Blend::Hard,
            "SoftLight" => Blend::Soft,
            "Difference" => Blend::Difference,
            "Exclusion" => Blend::Exclusion,
            "Hue" => Blend::Hue,
            "Saturation" => Blend::Saturation,
            "Color" => Blend::Color,
            "Luminosity" => Blend::Luminosity,
            _ => Blend::Normal,
        }
    }

    /// `b` is what is there, `s` what comes over it.
    fn both(self, b: [f32; 3], s: [f32; 3]) -> [f32; 3] {
        let hard = |b: f32, s: f32| if s <= 0.5 { b * 2.0 * s } else { b + (2.0 * s - 1.0) - b * (2.0 * s - 1.0) };
        let one = |b: f32, s: f32| match self {
            Blend::Multiply => b * s,
            Blend::Screen => b + s - b * s,
            Blend::Overlay => hard(s, b),
            Blend::Darken => b.min(s),
            Blend::Lighten => b.max(s),
            Blend::Dodge => {
                if b == 0.0 {
                    0.0
                } else if s >= 1.0 {
                    1.0
                } else {
                    (b / (1.0 - s)).min(1.0)
                }
            }
            Blend::Burn => {
                if b >= 1.0 {
                    1.0
                } else if s <= 0.0 {
                    0.0
                } else {
                    1.0 - ((1.0 - b) / s).min(1.0)
                }
            }
            Blend::Hard => hard(b, s),
            Blend::Soft => {
                if s <= 0.5 {
                    b - (1.0 - 2.0 * s) * b * (1.0 - b)
                } else {
                    let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
                    b + (2.0 * s - 1.0) * (d - b)
                }
            }
            Blend::Difference => (b - s).abs(),
            Blend::Exclusion => b + s - 2.0 * b * s,
            _ => s,
        };
        match self {
            Blend::Hue => bright(vivid(s, vivacity(b)), light(b)),
            Blend::Saturation => bright(vivid(b, vivacity(s)), light(b)),
            Blend::Color => bright(s, light(b)),
            Blend::Luminosity => bright(b, light(s)),
            _ => std::array::from_fn(|i| one(b[i], s[i])),
        }
    }
}

pub fn light(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn vivacity(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn vivid(c: [f32; 3], to: f32) -> [f32; 3] {
    let (lo, had) = (c[0].min(c[1]).min(c[2]), vivacity(c));
    c.map(|v| if had > 0.0 { (v - lo) * to / had } else { 0.0 })
}

fn bright(c: [f32; 3], to: f32) -> [f32; 3] {
    let d = to - light(c);
    let c = c.map(|v| v + d);
    let (l, lo, hi) = (light(c), c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    c.map(|mut v| {
        if lo < 0.0 {
            v = l + (v - l) * l / (l - lo);
        }
        if hi > 1.0 {
            v = l + (v - l) * (1.0 - l) / (hi - l);
        }
        v
    })
}

/// All parts of a pixel, less.
#[inline]
pub fn less(p: u32, a: u32) -> u32 {
    let half = |v: u32| {
        let v = v * a + 0x80_0080;
        v + (v >> 8 & 0xff00ff)
    };
    (half(p & 0xff00ff) >> 8 & 0xff00ff) | (half(p >> 8 & 0xff00ff) & 0xff00ff00)
}

#[inline]
pub fn over(d: u32, s: u32) -> u32 {
    s + less(d, 255 - (s >> 24))
}

/// The three colours from 0 to 1, and how much of them is there.
pub fn split(p: u32) -> ([f32; 3], f32) {
    let a = (p >> 24) as f32;
    let k = if a > 0.0 { 1.0 / a } else { 0.0 };
    ([(p >> 16 & 255) as f32 * k, (p >> 8 & 255) as f32 * k, (p & 255) as f32 * k], a / 255.0)
}

#[inline]
pub fn put(d: &mut u32, s: u32, blend: Blend) {
    if s >> 24 == 0 {
        return;
    }
    if blend == Blend::Normal {
        *d = if s >> 24 == 255 { s } else { over(*d, s) };
        return;
    }
    let ((cb, ab), (cs, a)) = (split(*d), split(s));
    let m = blend.both(cb, cs);
    let all = a + ab - a * ab;
    let c: [f32; 3] = std::array::from_fn(|i| (1.0 - a) * ab * cb[i] + a * (1.0 - ab) * cs[i] + a * ab * m[i]);
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    *d = q(all) << 24 | q(c[0]) << 16 | q(c[1]) << 8 | q(c[2]);
}

impl Layer {
    /// None when there is no room for it.
    pub fn new(a: &Area, with: u32) -> Option<Layer> {
        let _room = Room::list::<u32>(a.w() * a.h())?;
        Some(Layer { x: a.x0, y: a.y0, w: a.w(), h: a.h(), px: vec![with; a.w() * a.h()], _room })
    }

    /// A picture there where it belongs, with the room that it took.
    pub fn of(x: i32, y: i32, p: Picture, _room: Room) -> Layer {
        Layer { x, y, w: p.w, h: p.h, px: p.px, _room }
    }

    pub fn area(&self) -> Area {
        Area { x0: self.x, y0: self.y, x1: self.x + self.w as i32, y1: self.y + self.h as i32 }
    }

    /// The pixels of a row, from one place to another. Both have to be in it.
    pub fn row(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u32] {
        let r = (y - self.y) as usize * self.w;
        &mut self.px[r + (x0 - self.x) as usize..r + (x1 - self.x) as usize]
    }

    pub fn get(&self, x: i32, y: i32) -> u32 {
        let (x, y) = (x - self.x, y - self.y);
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h { 0 } else { self.px[y as usize * self.w + x as usize] }
    }
}

pub fn both(a: u8, b: u8) -> u8 {
    ((a as u32 * b as u32 + 127) / 255) as u8
}

/// Where a mask is.
pub fn area(m: &Mask) -> Area {
    Area { x0: m.x, y0: m.y, x1: m.x + m.w as i32, y1: m.y + m.h as i32 }
}

/// How much of a pixel a mask lets through; nothing outside of it.
#[inline]
pub fn at(m: &Mask, x: i32, y: i32) -> u8 {
    let (x, y) = (x - m.x, y - m.y);
    if x < 0 || y < 0 || x as usize >= m.w || y as usize >= m.h { 0 } else { m.data[y as usize * m.w + x as usize] }
}
