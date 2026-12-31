//! A pixel buffer (premultiplied ARGB) and the basic shapes drawn on it.
//! Callers use logical coordinates; the canvas applies the screen scale.

use crate::changes::{Log, Sum};
use crate::fast;
use crate::look::{self, Look};
use crate::path::Mask;
use crate::picture::Picture;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    pub fn inset(&self, d: f32) -> Rect {
        rect(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn intersect(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
}

/// Straight (not premultiplied) 0xAARRGGBB.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Color(pub u32);
impl Color {
    pub const WHITE: Color = Color(0xffff_ffff);
    pub const BLACK: Color = Color(0xff00_0000);
    pub const CLEAR: Color = Color(0);
    pub const fn rgb(v: u32) -> Color {
        Color(0xff00_0000 | v)
    }

    pub fn a(self) -> u32 {
        self.0 >> 24
    }

    pub fn channels(self) -> [f32; 4] {
        [(self.0 >> 16 & 255) as f32, (self.0 >> 8 & 255) as f32, (self.0 & 255) as f32, self.a() as f32]
    }

    pub fn from_channels(c: [f32; 4]) -> Color {
        let q = |v: f32| (v + 0.5).clamp(0.0, 255.0) as u32;
        Color(q(c[3]) << 24 | q(c[0]) << 16 | q(c[1]) << 8 | q(c[2]))
    }

    /// Multiply the opacity.
    pub fn fade(self, k: f32) -> Color {
        Color(((self.a() as f32 * k.clamp(0.0, 1.0) + 0.5) as u32) << 24 | self.0 & 0xff_ffff)
    }

    pub fn mix(self, o: Color, t: f32) -> Color {
        let (a, b) = (self.channels(), o.channels());
        Color::from_channels(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
    }

    pub fn premul(self) -> u32 {
        let a = self.a();
        scale(self.0 | 0xff00_0000, a)
    }

    pub fn luma(self) -> f32 {
        let c = self.channels();
        (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]) / 255.0
    }
}

#[derive(Clone, Copy)]
pub enum Fill {
    Solid(Color),
    /// Top to bottom.
    Down(Color, Color),
    /// Top left to bottom right.
    Across(Color, Color),
}

impl Fill {
    pub(crate) fn sum(&self, s: Sum) -> Sum {
        let of = |kind: u64, a: Color, b: Color| s.and(kind).and(a.0 as u64 | (b.0 as u64) << 32);
        match *self {
            Fill::Solid(c) => of(0, c, c),
            Fill::Down(a, b) => of(1, a, b),
            Fill::Across(a, b) => of(2, a, b),
        }
    }
}

impl From<Color> for Fill {
    fn from(c: Color) -> Fill {
        Fill::Solid(c)
    }
}

/// Multiply every channel by k/255.
#[inline(always)]
pub fn scale(p: u32, k: u32) -> u32 {
    let rb = (p & 0xff00ff) * k + 0x800080;
    let rb = ((rb + ((rb >> 8) & 0xff00ff)) >> 8) & 0xff00ff;
    let ag = ((p >> 8) & 0xff00ff) * k + 0x800080;
    let ag = (ag + ((ag >> 8) & 0xff00ff)) & 0xff00ff00;
    rb | ag
}

#[inline(always)]
pub fn over(d: u32, s: u32) -> u32 {
    s.wrapping_add(scale(d, 255 - (s >> 24)))
}

/// Between two colours, premultiplied and times 256.
fn ramp(a: Color, b: Color, t: f32) -> [f32; 4] {
    let (a, b) = (a.channels(), b.channels());
    let of = |c: [f32; 4], i: usize| if i == 3 { c[3] } else { c[i] * c[3] / 255.0 };
    std::array::from_fn(|i| (of(a, i) + (of(b, i) - of(a, i)) * t) * 256.0)
}

/// Repeatable noise in 0..256, to keep dark gradients from banding.
#[inline(always)]
pub fn noise(x: i32, y: i32) -> u32 {
    // The fraction of 52.98 * fraction(0.0671 x + 0.0058 y), in fixed point.
    let v = (x as u32).wrapping_mul(288_237_660).wrapping_add((y as u32).wrapping_mul(25_070_369));
    (v >> 6).wrapping_mul(3391) >> 24
}

#[inline(always)]
pub fn dither(x: i32, y: i32) -> f32 {
    noise(x, y) as f32 / 256.0 - 0.5
}

/// Signed distance to a rounded rectangle, and its outward direction.
#[inline(always)]
pub fn round_distance(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> (f32, f32, f32) {
    let (dx, dy) = (px - cx, py - cy);
    let (qx, qy) = (dx.abs() - hw + r, dy.abs() - hh + r);
    if qx > 0.0 && qy > 0.0 {
        let l = (qx * qx + qy * qy).sqrt();
        (l - r, qx / l * dx.signum(), qy / l * dy.signum())
    } else if qx > qy {
        (qx - r, dx.signum(), 0.0)
    } else {
        (qy - r, 0.0, dy.signum())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

pub struct Canvas<'a> {
    pub px: &'a mut [u32],
    pub w: usize,
    pub h: usize,
    pub scale: f32,
    pub clip: Clip,
    /// Everything drawn is multiplied by this.
    pub opacity: f32,
    /// Content fades out within this many logical pixels of the clip's top and bottom.
    pub fade: (f32, f32),
    /// The rows that clip began and ended at, whatever is cut out within it.
    edges: (i32, i32),
    pub look: Look,
    /// The parts that are painted, apart from each other; all else stays.
    pub(crate) parts: Vec<Clip>,
    /// Where what is drawn is noted.
    pub(crate) log: Option<Log>,
}

impl<'a> Canvas<'a> {
    pub fn new(px: &'a mut [u32], w: usize, h: usize, scale: f32) -> Canvas<'a> {
        let clip = Clip { x0: 0, y0: 0, x1: w as i32, y1: h as i32 };
        Canvas { px, w, h, scale, clip, opacity: 1.0, fade: (0.0, 0.0), edges: (0, h as i32), look: look::now(), parts: vec![clip], log: None }
    }

    /// Draw inside `r` only while `f` runs.
    pub fn clipped<R>(&mut self, r: Rect, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = self.clip;
        let s = self.scale;
        self.clip = Clip {
            x0: old.x0.max((r.x * s).round() as i32),
            y0: old.y0.max((r.y * s).round() as i32),
            x1: old.x1.min((r.right() * s).round() as i32),
            y1: old.y1.min((r.bottom() * s).round() as i32),
        };
        let out = f(self);
        self.clip = old;
        out
    }

    /// Like `clipped`, with content dissolving at the top and bottom edges.
    pub fn scrolled<R>(&mut self, r: Rect, top: f32, bottom: f32, f: impl FnOnce(&mut Self) -> R) -> R {
        self.clipped(r, |c| {
            let old = (c.fade, c.edges);
            (c.fade, c.edges) = ((top, bottom), (c.clip.y0, c.clip.y1));
            let out = f(c);
            (c.fade, c.edges) = old;
            out
        })
    }

    pub fn faded<R>(&mut self, k: f32, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = self.opacity;
        self.opacity = old * k.clamp(0.0, 1.0);
        let out = f(self);
        self.opacity = old;
        out
    }

    /// Paint the parts of `area` that are to be painted, with the clip set to
    /// each. `sum` stands for what is drawn; the clip and how much shows are
    /// added here.
    pub(crate) fn within(&mut self, area: Clip, sum: impl FnOnce(Sum) -> Sum, paint: impl Fn(&mut Self)) {
        let area = area.cut(&self.clip);
        if area.empty() {
            return;
        }
        if self.log.is_some() {
            let sum = sum(self.shows());
            self.log.as_mut().unwrap().mark(area, sum);
        }
        self.each(area, paint);
    }

    /// What decides how much of anything drawn now is seen.
    pub(crate) fn shows(&self) -> Sum {
        let s = Sum::new(self.opacity.to_bits() as u64);
        if self.fade == (0.0, 0.0) { s } else { s.floats(&[self.fade.0, self.fade.1]).and(self.edges.0 as u32 as u64 | (self.edges.1 as u32 as u64) << 32) }
    }

    pub(crate) fn each(&mut self, area: Clip, paint: impl Fn(&mut Self)) {
        let whole = self.clip;
        for i in 0..self.parts.len() {
            self.clip = area.cut(&self.parts[i]);
            if !self.clip.empty() {
                paint(self);
            }
        }
        self.clip = whole;
    }

    #[inline(always)]
    fn row_opacity(&self, y: i32) -> u32 {
        let mut k = self.opacity;
        if self.fade.0 > 0.0 {
            k *= ((y - self.edges.0) as f32 / (self.fade.0 * self.scale)).clamp(0.0, 1.0);
        }
        if self.fade.1 > 0.0 {
            k *= ((self.edges.1 - 1 - y) as f32 / (self.fade.1 * self.scale)).clamp(0.0, 1.0);
        }
        (k * 255.0 + 0.5) as u32
    }

    pub fn clear(&mut self) {
        for p in &self.parts {
            for y in p.y0..p.y1 {
                self.px[y as usize * self.w..][p.x0 as usize..p.x1 as usize].fill(0);
            }
        }
    }

    pub fn fill_rect(&mut self, r: Rect, c: impl Into<Fill>) {
        self.fill_round(r, 0.0, c);
    }

    pub fn fill_round(&mut self, r: Rect, radius: f32, fill: impl Into<Fill>) {
        self.shape(r, self.look.corner(radius, r.w, r.h), None, self.surface(fill.into()));
    }

    /// A line of `width` just inside the edge.
    pub fn stroke_round(&mut self, r: Rect, radius: f32, width: f32, fill: impl Into<Fill>) {
        self.shape(r, self.look.corner(radius, r.w, r.h), Some(width), self.surface(fill.into()));
    }

    fn surface(&self, f: Fill) -> Fill {
        let of = |c| self.look.surface(c);
        match f {
            Fill::Solid(c) => Fill::Solid(of(c)),
            Fill::Down(a, b) => Fill::Down(of(a), of(b)),
            Fill::Across(a, b) => Fill::Across(of(a), of(b)),
        }
    }

    /// Exactly this shape in exactly these colours, whatever the look is.
    pub fn fill_exact(&mut self, r: Rect, radius: f32, fill: impl Into<Fill>) {
        self.shape(r, radius, None, fill.into());
    }

    pub fn stroke_exact(&mut self, r: Rect, radius: f32, width: f32, fill: impl Into<Fill>) {
        self.shape(r, radius, Some(width), fill.into());
    }

    fn shape(&mut self, r: Rect, radius: f32, stroke: Option<f32>, fill: Fill) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let s = self.scale;
        let area = Clip { x0: (r.x * s).floor() as i32, y0: (r.y * s).floor() as i32, x1: (r.right() * s).ceil() as i32, y1: (r.bottom() * s).ceil() as i32 };
        let sum = |s: Sum| fill.sum(s.and(1).floats(&[r.x, r.y, r.w, r.h, radius, stroke.unwrap_or(-1.0)]));
        self.within(area, sum, |c| c.shape_part(r, radius, stroke, fill));
    }

    fn shape_part(&mut self, r: Rect, radius: f32, stroke: Option<f32>, fill: Fill) {
        let s = self.scale;
        let (x0, y0, x1, y1) = (r.x * s, r.y * s, r.right() * s, r.bottom() * s);
        let (hw, hh) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
        let (cx, cy) = (x0 + hw, y0 + hh);
        let rad = (radius * s).min(hw).min(hh);
        let line = stroke.map(|w| (w * s).max(1.0));
        let cx0 = self.clip.x0.max(x0.floor() as i32);
        let cx1 = self.clip.x1.min(x1.ceil() as i32);
        // How far in from the side a row may still be partly covered.
        let edge = rad.max(line.unwrap_or(0.0)).ceil() as i32 + 1;
        for y in self.clip.y0.max(y0.floor() as i32)..self.clip.y1.min(y1.ceil() as i32) {
            let k = self.row_opacity(y);
            if k == 0 {
                continue;
            }
            let base = y as usize * self.w;
            let flat = match fill {
                Fill::Solid(c) => Some(scale(c.premul(), k)),
                _ => None,
            };
            let t = ((y as f32 + 0.5 - y0) / (y1 - y0)).clamp(0.0, 1.0);
            // Premultiplied, 8 bits of fraction: the value at the left and how much it grows per pixel.
            let (from, grow) = match fill {
                Fill::Solid(_) => ([0.0; 4], [0.0; 4]),
                Fill::Down(a, b) => (ramp(a, b, t), [0.0; 4]),
                Fill::Across(a, b) => {
                    let (l, r) = (ramp(a, b, t / 2.0), ramp(a, b, (t + 1.0) / 2.0));
                    (l, std::array::from_fn(|i| (r[i] - l[i]) / (x1 - x0)))
                }
            };
            let level = grow == [0.0; 4];
            let fixed: [u32; 4] = from.map(|v| v as u32);
            let alpha = (fixed[3] + 128) >> 8;
            let even = |x: i32| -> u32 {
                let n = noise(x, y);
                let q = |v: u32| ((v + n) >> 8).min(alpha);
                alpha << 24 | q(fixed[0]) << 16 | q(fixed[1]) << 8 | q(fixed[2])
            };
            let shade = |x: i32| -> u32 {
                if let Some(c) = flat {
                    return c;
                }
                if level {
                    return scale(even(x), k);
                }
                let (n, dx) = (noise(x, y), x as f32 + 0.5 - x0);
                let alpha = ((from[3] + grow[3] * dx).max(0.0) as u32 + 128) >> 8;
                let q = |i: usize| (((from[i] + grow[i] * dx).max(0.0) as u32 + n) >> 8).min(alpha);
                scale(alpha << 24 | q(0) << 16 | q(1) << 8 | q(2), k)
            };
            let from_top = (y as f32 + 0.5 - y0).min(y1 - y as f32 - 0.5);
            let straight = from_top > edge as f32;
            let (solid0, solid1) = if from_top > rad.max(1.0) || (rad == 0.0 && from_top >= 0.5) {
                (x0.ceil() as i32 + if rad > 0.0 || line.is_some() { edge } else { 0 }, x1.floor() as i32 - if rad > 0.0 || line.is_some() { edge } else { 0 })
            } else {
                (i32::MAX, i32::MAX)
            };
            let mut x = cx0;
            while x < cx1 {
                if x >= solid0 && x < solid1 && line.is_none() {
                    let end = solid1.min(cx1);
                    let row = &mut self.px[base + x as usize..base + end as usize];
                    match flat {
                        Some(c) if c >> 24 == 255 => row.fill(c),
                        Some(0) => {}
                        Some(c) => fast::solid(row, c),
                        None if level => fast::even(row, x, y, [fixed[0], fixed[1], fixed[2]], alpha, k),
                        None => {
                            for (i, p) in row.iter_mut().enumerate() {
                                *p = over(*p, shade(x + i as i32));
                            }
                        }
                    }
                    x = end;
                    continue;
                }
                if line.is_some() && straight && x >= solid0 && x < solid1 {
                    x = solid1.min(cx1);
                    continue;
                }
                let (d, _, _) = round_distance(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hw, hh, rad);
                let mut cov = (0.5 - d).clamp(0.0, 1.0);
                if let Some(w) = line {
                    cov *= (0.5 + d + w).clamp(0.0, 1.0);
                }
                if cov > 0.0 {
                    let p = &mut self.px[base + x as usize];
                    *p = over(*p, scale(shade(x), (cov * 255.0 + 0.5) as u32));
                }
                x += 1;
            }
        }
    }

    /// A soft shadow around `r`, never painted under it, so glass stays clear.
    pub fn shadow(&mut self, r: Rect, radius: f32, blur: f32, dy: f32, c: Color) {
        self.shadow_exact(r, self.look.corner(radius, r.w, r.h), blur, dy, c);
    }

    pub fn shadow_exact(&mut self, r: Rect, radius: f32, blur: f32, dy: f32, c: Color) {
        let dark = c.a() as f32 * self.look.shadow * if self.look.light { 0.6 } else { 1.0 };
        let color = Color((dark.min(255.0) as u32) << 24 | c.0 & 0xff_ffff).premul();
        if color == 0 {
            return;
        }
        let s = self.scale;
        let reach = (blur * s * 1.5).ceil() as i32;
        let area = Clip {
            x0: (r.x * s) as i32 - reach,
            y0: (r.y * s) as i32 - reach,
            x1: (r.x * s + r.w * s) as i32 + reach,
            y1: (r.y * s + r.h * s + dy * s) as i32 + reach,
        };
        let sum = |s: Sum| s.and(2).and(color as u64).floats(&[r.x, r.y, r.w, r.h, radius, blur, dy]);
        self.within(area, sum, |c| c.shadow_part(r, radius, blur, dy, color));
    }

    fn shadow_part(&mut self, r: Rect, radius: f32, blur: f32, dy: f32, color: u32) {
        let s = self.scale;
        let (hw, hh) = (r.w * s / 2.0, r.h * s / 2.0);
        let (cx, cy) = (r.x * s + hw, r.y * s + hh);
        let (rad, sigma) = ((radius * s).min(hw).min(hh), blur * s / 2.0);
        // All of it may be behind what casts it.
        let Clip { x0, y0, x1, y1 } = self.clip;
        let deep = rad * 0.3 + 1.0;
        if x0 as f32 > cx - hw + deep && y0 as f32 > cy - hh + deep && (x1 as f32) < cx + hw - deep && (y1 as f32) < cy + hh - deep {
            return;
        }
        let table: [f32; 257] = std::array::from_fn(|i| {
            // A Gaussian's falloff across a straight edge.
            let t = (i as f32 / 256.0 * 2.0 - 1.0) * 3.0;
            255.0 * 256.0 / (1.0 + (1.702 * t).exp())
        });
        let round = (rad + sigma).min(hw).min(hh);
        let low = cy + dy * s;
        let at = |x: i32, y: i32| -> u32 {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let outside = (round_distance(px, py, cx, cy, hw, hh, rad).0 + 0.5).clamp(0.0, 1.0);
            if outside == 0.0 {
                return 0;
            }
            let (d, _, _) = round_distance(px, py, cx, low, hw, hh, round);
            let v = ((d / (3.0 * sigma) + 1.0) * 128.0).clamp(0.0, 255.999);
            let i = v as usize;
            ((table[i] + (table[i + 1] - table[i]) * v.fract()) * outside) as u32
        };
        // Away from the corners every column, and every row, is like the next.
        let flat = ((cx - hw + round).ceil() as i32 + 1, (cx + hw - round) as i32 - 1);
        let still = ((cy.max(low) - hh + round).ceil() as i32 + 1, (cy.min(low) + hh - round) as i32 - 1);
        let mut line = vec![0u32; (x1 - x0) as usize];
        // Where a row is behind what casts the shadow: from the first to the second.
        let mut behind = (0, 0);
        for y in y0..y1 {
            if !(y > still.0 && y < still.1 && y > y0) {
                let mut x = x0;
                while x < x1 {
                    let v = at(x, y);
                    line[(x - x0) as usize] = v;
                    if x == flat.0 && flat.1 > x {
                        let end = flat.1.min(x1);
                        line[(x - x0) as usize..(end - x0) as usize].fill(v);
                        x = end;
                    } else {
                        x += 1;
                    }
                }
                let middle = ((cx as i32).clamp(x0, x1) - x0) as usize;
                let zeros = |v: &mut dyn Iterator<Item = &u32>| v.take_while(|v| **v == 0).count();
                behind = (middle - zeros(&mut line[..middle].iter().rev()), middle + zeros(&mut line[middle..].iter()));
            }
            let k = self.row_opacity(y);
            let row = &mut self.px[y as usize * self.w..][x0 as usize..x1 as usize];
            fast::shadow(&mut row[..behind.0], &line[..behind.0], x0, y, color, k);
            fast::shadow(&mut row[behind.1..], &line[behind.1..], x0 + behind.1 as i32, y, color, k);
        }
    }

    /// Paint `c` through a coverage mask placed at device pixel (x, y).
    pub fn mask(&mut self, m: &[u8], mw: usize, mh: usize, x: i32, y: i32, c: Color) {
        let color = self.look.ink(c).premul();
        let area = Clip { x0: x, y0: y, x1: x + mw as i32, y1: y + mh as i32 };
        let sum = |s: Sum| s.and(3).and(color as u64).and(x as u32 as u64 | (y as u32 as u64) << 32).and(mw as u64).bytes(&m[..mw * mh]);
        self.within(area, sum, |c| c.mask_part(m, mw, mh, x, y, color));
    }

    fn mask_part(&mut self, m: &[u8], mw: usize, mh: usize, x: i32, y: i32, color: u32) {
        let (x0, x1) = (self.clip.x0.max(x), self.clip.x1.min(x + mw as i32));
        if x0 >= x1 {
            return;
        }
        for py in self.clip.y0.max(y)..self.clip.y1.min(y + mh as i32) {
            let k = self.row_opacity(py);
            if k == 0 {
                continue;
            }
            let color = scale(color, k);
            let row = &m[(py - y) as usize * mw..][(x0 - x) as usize..(x1 - x) as usize];
            let out = &mut self.px[py as usize * self.w..][x0 as usize..x1 as usize];
            for (p, &v) in out.iter_mut().zip(row) {
                if v != 0 {
                    *p = over(*p, scale(color, v as u32));
                }
            }
        }
    }

    pub fn draw_mask(&mut self, m: &Mask, c: Color) {
        self.mask(&m.data, m.w, m.h, m.x, m.y, c);
    }

    /// Draw a picture 1:1 in device pixels when sizes match, else resampled.
    pub fn picture(&mut self, p: &Picture, r: Rect, radius: f32) {
        self.picture_in(p, r, r, radius);
    }

    /// Only what is within `seen`, which has the round corners.
    pub fn picture_in(&mut self, p: &Picture, r: Rect, seen: Rect, radius: f32) {
        let s = self.scale;
        let (x, y) = ((r.x * s).round() as i32, (r.y * s).round() as i32);
        let (w, h) = ((r.w * s).round() as i32, (r.h * s).round() as i32);
        if w <= 0 || h <= 0 || p.w == 0 || p.h == 0 {
            return;
        }
        let whole = Clip { x0: x, y0: y, x1: x + w, y1: y + h };
        let (vx, vy) = ((seen.x * s).round() as i32, (seen.y * s).round() as i32);
        let round = Clip { x0: vx, y0: vy, x1: vx + (seen.w * s).round() as i32, y1: vy + (seen.h * s).round() as i32 };
        let area = Clip { x0: whole.x0.max(round.x0), y0: whole.y0.max(round.y0), x1: whole.x1.min(round.x1), y1: whole.y1.min(round.y1) };
        if area.x0 >= area.x1 || area.y0 >= area.y1 {
            return;
        }
        let rad = self.look.corner(radius, seen.w, seen.h) * s;
        let sum = |s: Sum| s.and(4).clip(&whole).clip(&round).floats(&[radius]).and(p.w as u64).pixels(&p.px);
        self.within(area, sum, |c| c.picture_part(p, r, round, rad));
    }

    fn picture_part(&mut self, p: &Picture, r: Rect, seen: Clip, rad: f32) {
        let s = self.scale;
        let (x, y) = ((r.x * s).round() as i32, (r.y * s).round() as i32);
        let (w, h) = ((r.w * s).round() as i32, (r.h * s).round() as i32);
        let same = p.w as i32 == w && p.h as i32 == h;
        let (hw, hh) = ((seen.x1 - seen.x0) as f32 / 2.0, (seen.y1 - seen.y0) as f32 / 2.0);
        let rad = rad.min(hw).min(hh);
        let (sx, sy) = (p.w as f32 / w as f32, p.h as f32 / h as f32);
        for py in self.clip.y0.max(y).max(seen.y0)..self.clip.y1.min(y + h).min(seen.y1) {
            let k = self.row_opacity(py);
            if k == 0 {
                continue;
            }
            let near_corner = rad > 0.0 && ((py - seen.y0) as f32 <= rad || (seen.y1 - py) as f32 <= rad + 1.0);
            for px in self.clip.x0.max(x).max(seen.x0)..self.clip.x1.min(x + w).min(seen.x1) {
                let mut c = if same {
                    p.px[(py - y) as usize * p.w + (px - x) as usize]
                } else {
                    p.sample(((px - x) as f32 + 0.5) * sx - 0.5, ((py - y) as f32 + 0.5) * sy - 0.5)
                };
                if near_corner {
                    let (d, _, _) = round_distance(px as f32 + 0.5, py as f32 + 0.5, seen.x0 as f32 + hw, seen.y0 as f32 + hh, hw, hh, rad);
                    c = scale(c, ((0.5 - d).clamp(0.0, 1.0) * 255.0) as u32);
                }
                if k != 255 {
                    c = scale(c, k);
                }
                if c != 0 {
                    let o = &mut self.px[py as usize * self.w + px as usize];
                    *o = over(*o, c);
                }
            }
        }
    }
}
