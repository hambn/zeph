//! Glass inside the window: whatever is already drawn under a surface is
//! blurred, bent at the rim and lit from above. The desktop behind the window
//! is blurred by the compositor; this handles our own content.

use crate::canvas::{Canvas, Clip, Color, Fill, Rect, dither, noise, round_distance};
use crate::changes::Sum;
use crate::fast::wide;
use crate::look::Stuff;

pub struct Glass {
    pub radius: f32,
    pub blur: f32,
    /// Laid over the blurred content, top and bottom.
    pub tint: (Color, Color),
    /// How far the rim bends what lies beneath, and how wide the rim is.
    pub bend: f32,
    pub rim: f32,
    pub shadow: f32,
}

impl Glass {
    /// A floating menu.
    pub const MENU: Glass = Glass {
        radius: 16.0,
        blur: 22.0,
        tint: (Color(0xb832353c), Color(0xc41b1d22)),
        bend: 16.0,
        rim: 13.0,
        shadow: 34.0,
    };
    /// A floating pill or button.
    pub const PILL: Glass = Glass {
        radius: 100.0,
        blur: 12.0,
        tint: (Color(0x8a4a4e58), Color(0x9a2a2d34)),
        bend: 9.0,
        rim: 9.0,
        shadow: 14.0,
    };
}

/// A quarter-size copy of what is beneath a pane.
pub(crate) struct Small {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

/// How many pixels, across and down, make one of the copy.
const DOWN: usize = 4;

impl Small {
    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        let (x, y) = (x.clamp(0.0, (self.w - 1) as f32), y.clamp(0.0, (self.h - 1) as f32));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let (a, b) = (&self.px[y0 * self.w + x0], &self.px[y0 * self.w + x1]);
        let (c, d) = (&self.px[y1 * self.w + x0], &self.px[y1 * self.w + x1]);
        std::array::from_fn(|i| {
            let t = a[i] + (b[i] - a[i]) * fx;
            t + (c[i] + (d[i] - c[i]) * fx - t) * fy
        })
    }

    /// A row of it, from between two of its own.
    fn between(&self, y: f32, out: &mut [[f32; 4]]) {
        let y = y.clamp(0.0, (self.h - 1) as f32);
        let (y0, fy) = (y as usize, y.fract());
        let (a, b) = (&self.px[y0 * self.w..][..self.w], &self.px[(y0 + 1).min(self.h - 1) * self.w..][..self.w]);
        for ((o, a), b) in out.as_flattened_mut().iter_mut().zip(a.as_flattened()).zip(b.as_flattened()) {
            *o = a + (b - a) * fy;
        }
    }

    /// The part of `px` from (x0, y0) to (x1, y1).
    fn of(px: &[u32], wide: usize, at: &Clip) -> Small {
        let (x0, y0, x1, y1) = (at.x0 as usize, at.y0 as usize, at.x1 as usize, at.y1 as usize);
        let (w, h) = ((x1 - x0).div_ceil(DOWN), (y1 - y0).div_ceil(DOWN));
        let mut small = Small { w, h, px: vec![[0.0; 4]; w * h] };
        let mut sums = vec![[0u32; 4]; w];
        for (y, out) in small.px.chunks_exact_mut(w).enumerate() {
            let top = y0 + y * DOWN;
            let rows = (y1 - top).min(DOWN);
            sums.fill([0; 4]);
            for row in 0..rows {
                gather(&mut sums, &px[(top + row) * wide..][x0..x1]);
            }
            for (x, (o, a)) in out.iter_mut().zip(&sums).enumerate() {
                let n = rows * (x1 - x0 - x * DOWN).min(DOWN);
                *o = a.map(|v| v as f32 / n as f32);
            }
        }
        small
    }

    /// Three box blurs, close enough to a Gaussian.
    fn blur(&mut self, radius: usize) {
        if radius == 0 {
            return;
        }
        let (w, h) = (self.w, self.h);
        let mut from = std::mem::take(&mut self.px);
        let mut to = vec![[0f32; 4]; w * h];
        let mut sum = vec![[0f32; 4]; w];
        for _ in 0..3 {
            for (row, out) in from.chunks_exact(w).zip(to.chunks_exact_mut(w)) {
                along(row, out, radius);
            }
            down(&to, &mut from, &mut sum, radius);
        }
        self.px = from;
    }
}

wide! {
    /// Add a row of pixels to what it is part of.
    gather(sums: &mut [[u32; 4]], row: &[u32]) {
        for (a, four) in sums.iter_mut().zip(row.chunks(DOWN)) {
            for p in four {
                a[0] += p >> 24;
                a[1] += p >> 16 & 255;
                a[2] += p >> 8 & 255;
                a[3] += p & 255;
            }
        }
    }
}

/// The mean of the `r` pixels on both sides of each, along a row.
fn along(px: &[[f32; 4]], out: &mut [[f32; 4]], r: usize) {
    let k = 1.0 / (2 * r + 1) as f32;
    let last = px.len() - 1;
    let mut sum = [0f32; 4];
    let at = |i: isize| px[i.clamp(0, last as isize) as usize];
    for i in -(r as isize)..=r as isize {
        let p = at(i);
        for c in 0..4 {
            sum[c] += p[c];
        }
    }
    for (i, o) in out.iter_mut().enumerate() {
        *o = sum.map(|v| v * k);
        let (a, b) = (px[(i + r + 1).min(last)], px[i.saturating_sub(r)]);
        for c in 0..4 {
            sum[c] += a[c] - b[c];
        }
    }
}

wide! {
    /// The same from top to bottom, for all columns at once.
    down(px: &[[f32; 4]], out: &mut [[f32; 4]], sum: &mut [[f32; 4]], r: usize) {
        let w = sum.len();
        let last = px.len() / w - 1;
        let k = 1.0 / (2 * r + 1) as f32;
        let row = |y: usize| px[y.min(last) * w..][..w].as_flattened();
        let sum = sum.as_flattened_mut();
        sum.fill(0.0);
        for i in 0..2 * r + 1 {
            for (s, p) in sum.iter_mut().zip(row(i.saturating_sub(r))) {
                *s += p;
            }
        }
        for (y, out) in out.chunks_exact_mut(w).enumerate() {
            let (a, b) = (row(y + r + 1), row(y.saturating_sub(r)));
            for (((o, s), a), b) in out.as_flattened_mut().iter_mut().zip(sum.iter_mut()).zip(a).zip(b) {
                *o = *s * k;
                *s += a - b;
            }
        }
    }
}

/// How the rim of a pane catches the light.
#[derive(Clone, Copy)]
pub struct Edge {
    /// How far in the light reaches.
    pub width: f32,
    /// How bright it is, 0 to 1.
    pub light: f32,
    /// How much of a rainbow is in it, as on a soap bubble.
    pub hue: f32,
}

impl Canvas<'_> {
    /// A thick, lit rim inside `r`, bright at the upper left and answered
    /// weakly at the lower right.
    pub fn edge(&mut self, r: Rect, radius: f32, e: &Edge) {
        let sum = |s: Sum| s.and(5).floats(&[r.x, r.y, r.w, r.h, radius, e.width, e.light, e.hue]);
        self.within(around(r, self.scale), sum, |c| c.edge_part(r, radius, e));
    }

    fn edge_part(&mut self, r: Rect, radius: f32, e: &Edge) {
        let s = self.scale;
        let (hw, hh) = (r.w * s / 2.0, r.h * s / 2.0);
        let (cx, cy) = (r.x * s + hw, r.y * s + hh);
        let rad = (radius * s).min(hw).min(hh);
        let wide = (e.width * s).min(hw).min(hh).max(1.0);
        let (x0, x1) = ((cx - hw).floor() as i32, (cx + hw).ceil() as i32);
        let (y0, y1) = ((cy - hh).floor() as i32, (cy + hh).ceil() as i32);
        let clip = self.clip;
        let inner = wide.max(rad).ceil() as i32 + 1;
        let k = self.opacity * 255.0;
        for y in y0.max(clip.y0)..y1.min(clip.y1) {
            let near = (y - y0).min(y1 - 1 - y) <= inner;
            let mut x = x0.max(clip.x0);
            while x < x1.min(clip.x1) {
                // Between the sides there is nothing to light.
                if !near && x >= x0 + inner && x < x1 - inner {
                    x = x1 - inner;
                    continue;
                }
                let (d, nx, ny) = round_distance(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hw, hh, rad);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                let depth = (-d / wide).clamp(0.0, 1.0);
                if cov > 0.0 && depth < 1.0 {
                    let lens = (1.0 - depth) * (1.0 - depth);
                    let line = (1.0 - (-d - 0.5 * s) / (1.2 * s)).clamp(0.0, 1.0);
                    let facing = -(nx * 0.5 + ny * 0.86);
                    let lit = if facing > 0.0 { facing } else { -facing * 0.5 };
                    // A second, darker band just inside makes the pane look thick.
                    let deep = ((depth - 0.35) * 4.0).clamp(0.0, 1.0) * (1.0 - depth) * 0.35;
                    let v = (line * (0.25 + 0.75 * lit) + lens * lens * lit * 0.55 + lens * 0.1) * e.light;
                    let a = (v * k * cov).min(255.0);
                    let c: [f32; 3] = if e.hue > 0.0 {
                        let turn = ny.atan2(nx) * 1.5 + depth * 5.0;
                        std::array::from_fn(|i| 1.0 - e.hue * (0.5 - 0.5 * (turn + i as f32 * 2.094).cos()))
                    } else {
                        [1.0; 3]
                    };
                    let o = &mut self.px[y as usize * self.w + x as usize];
                    let shade = 1.0 - (deep * (1.0 - lit) * e.light * cov * self.opacity).clamp(0.0, 1.0);
                    let old = [*o >> 24, *o >> 16 & 255, *o >> 8 & 255, *o & 255].map(|v| v as f32);
                    let rest = 1.0 - a / 255.0;
                    let na = (old[0] * rest + a + 0.5).min(255.0);
                    let m = |i: usize| (old[i + 1] * shade * rest + a * c[i] + 0.5).clamp(0.0, na) as u32;
                    *o = (na as u32) << 24 | m(0) << 16 | m(1) << 8 | m(2);
                }
                x += 1;
            }
        }
    }

    /// Fine grain, as on frosted glass.
    pub fn grain(&mut self, r: Rect, radius: f32, k: f32) {
        self.within(around(r, self.scale), |s| s.and(6).floats(&[r.x, r.y, r.w, r.h, radius, k]), |c| c.grain_part(r, radius, k));
    }

    fn grain_part(&mut self, r: Rect, radius: f32, k: f32) {
        let s = self.scale;
        let (hw, hh) = (r.w * s / 2.0, r.h * s / 2.0);
        let (cx, cy) = (r.x * s + hw, r.y * s + hh);
        let rad = (radius * s).min(hw).min(hh);
        let Clip { x0, x1, .. } = self.clip;
        for y in ((cy - hh).ceil() as i32).max(self.clip.y0)..((cy + hh) as i32).min(self.clip.y1) {
            let deep = (y as f32 + 0.5 - cy).abs() - hh + rad;
            let cut = if deep > 0.0 { (rad - (rad * rad - deep * deep).max(0.0).sqrt()).ceil() as i32 } else { 0 };
            let (a, b) = ((cx - hw).ceil() as i32 + cut, x1.min((cx + hw) as i32 - cut));
            // Noise that looks the same in every direction.
            let mut n = (y as u32).wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
            for x in a..b.max(a) {
                n = n.wrapping_mul(1_664_525).wrapping_add(x as u32 | 1);
                if x < x0 {
                    continue;
                }
                let v = (((n >> 16 ^ n >> 24) & 255) as f32 / 255.0 * k * 255.0) as u32;
                let o = &mut self.px[y as usize * self.w + x as usize];
                let a = v.min(255);
                *o = crate::canvas::over(*o, a << 24 | a << 16 | a << 8 | a);
            }
        }
    }

    pub fn glass(&mut self, r: Rect, g: &Glass) {
        if r.w < 2.0 || r.h < 2.0 || self.opacity <= 0.0 {
            return;
        }
        let look = self.look;
        let g = &Glass { radius: look.corner(g.radius, r.w, r.h), tint: g.tint, ..*g };
        // Light glass is tinted white instead of black.
        let pale = |c: Color| if look.light { Color(((c.a() + 24).min(255)) << 24 | 0xf7f8fa) } else { c };
        let (tint, bend, rim, shine) = match look.stuff {
            Stuff::Glass => ((pale(g.tint.0), pale(g.tint.1)), g.bend, g.rim, 1.0),
            Stuff::Liquid => ((pale(g.tint.0).fade(0.62), pale(g.tint.1).fade(0.68)), g.bend * 2.4, g.rim * 1.5, 2.0),
            Stuff::Matt => ((pale(g.tint.0).mix(look.plain, 0.5), pale(g.tint.1).mix(look.plain, 0.5)), 0.0, g.rim, 0.0),
            Stuff::Plain => {
                if g.shadow > 0.0 {
                    self.shadow_exact(r, g.radius.min(r.w / 2.0).min(r.h / 2.0), g.shadow * 0.6, g.shadow * 0.15, Color(0x70000000));
                }
                self.fill_exact(r, g.radius, look.plain);
                let line = if look.light { Color(0x30000000) } else { Color(0x30ffffff) };
                return self.stroke_exact(r, g.radius, 1.0, Fill::Solid(line));
            }
        };
        if g.shadow > 0.0 {
            self.shadow_exact(r, g.radius.min(r.w / 2.0).min(r.h / 2.0), g.shadow, g.shadow * 0.28, Color(0x8a000000));
        }
        let s = self.scale;
        let margin = (g.blur * s).ceil() as i32;
        let whole = around(r, s);
        let area = whole.cut(&self.clip);
        // Everything that shows through it.
        let sees = Clip { x0: whole.x0 - margin, y0: whole.y0 - margin, x1: whole.x1 + margin, y1: whole.y1 + margin };
        let sees = sees.cut(&Clip { x0: 0, y0: 0, x1: self.w as i32, y1: self.h as i32 });
        if area.empty() || sees.empty() {
            return;
        }
        let sum = tint_sum(self.shows(), tint).floats(&[r.x, r.y, r.w, r.h, g.radius, g.blur, bend, rim, shine]);
        let sum = self.log.as_mut().map(|l| l.pane(area, sees, sum));
        if !self.parts.iter().any(|p| !p.cut(&area).empty()) {
            return;
        }
        let known = sum.zip(self.log.as_mut()).and_then(|(sum, l)| l.blurred(sum));
        let small = known.unwrap_or_else(|| {
            let mut small = Small::of(self.px, self.w, &sees);
            small.blur(((g.blur * s / DOWN as f32) / 2.2).round().max(1.0) as usize);
            small
        });
        self.each(area, |c| c.pane_part(r, g.radius, &small, (sees.x0, sees.y0), tint, bend, rim, shine));
        if let Some((sum, l)) = sum.zip(self.log.as_mut()) {
            l.keep(sum, small);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pane_part(&mut self, r: Rect, radius: f32, small: &Small, (gx, gy): (i32, i32), tint: (Color, Color), bend: f32, rim: f32, shine: f32) {
        let s = self.scale;
        let (hw, hh) = (r.w * s / 2.0, r.h * s / 2.0);
        let (cx, cy) = (r.x * s + hw, r.y * s + hh);
        let rad = (radius * s).min(hw).min(hh);
        let rim = (rim * s).min(hw).min(hh);
        let bend = bend * s;
        let (t0, t1) = (tint.0.channels(), tint.1.channels());
        let k = self.opacity;
        // Further in than the light and the bend reach, every row is alike.
        let deep = rim.max(1.5 * s).ceil() as i32 + 1;
        let mut between = vec![[0f32; 4]; small.w];
        for y in self.clip.y0..self.clip.y1 {
            let t = ((y as f32 + 0.5 - r.y * s) / (r.h * s)).clamp(0.0, 1.0);
            let ta = (t0[3] + (t1[3] - t0[3]) * t) / 255.0;
            let tint: [f32; 3] = std::array::from_fn(|i| (t0[i] + (t1[i] - t0[i]) * t) * ta);
            let from_edge = (y as f32 + 0.5 - (cy - hh)).min(cy + hh - y as f32 - 0.5);
            let side = if from_edge > rad.max(deep as f32) { deep } else if from_edge > deep as f32 { deep.max(rad.ceil() as i32 + 1) } else { i32::MAX / 2 };
            let Clip { x0, x1, .. } = self.clip;
            let (mut left, mut right) = (((cx - hw).ceil() as i32 + side).max(x0), ((cx + hw) as i32 - side).min(x1));
            if left >= right || k < 1.0 {
                (left, right) = (x1, x1);
            } else {
                small.between((y as f32 + 0.5 - gy as f32) / DOWN as f32 - 0.5, &mut between);
                inside(&mut self.px[y as usize * self.w..][left as usize..right as usize], &between, left, y, gx, ta, tint);
            }
            for x in (x0..left).chain(right..x1) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (d, nx, ny) = round_distance(px, py, cx, cy, hw, hh, rad);
                let cov = (0.5 - d).clamp(0.0, 1.0) * k;
                if cov <= 0.0 {
                    continue;
                }
                let depth = (-d / rim).clamp(0.0, 1.0);
                let lens = (1.0 - depth) * (1.0 - depth);
                // A thick edge shows what lies further in, squeezed towards the rim.
                let (ox, oy) = (nx * lens * bend, ny * lens * bend);
                let q = small.sample((px - ox - gx as f32) / DOWN as f32 - 0.5, (py - oy - gy as f32) / DOWN as f32 - 0.5);
                // Glass deepens the colours it gathers.
                let grey = 0.3 * q[1] + 0.59 * q[2] + 0.11 * q[3];
                let mut c: [f32; 3] = std::array::from_fn(|i| {
                    let v = (grey + (q[i + 1] - grey) * 1.45).clamp(0.0, 255.0);
                    v * (1.0 - ta) + tint[i]
                });
                let mut a = q[0] * (1.0 - ta) + ta * 255.0;
                // Light from the upper left, with a weaker answer across from it.
                let facing = -(nx * 0.45 + ny * 0.89);
                let line = (1.0 - (-d - 0.5 * s) / s).clamp(0.0, 1.0);
                let lit = if facing > 0.0 { facing * 0.34 } else { -facing * 0.13 } + 0.09;
                let glow = lens * if facing > 0.0 { facing * 0.07 } else { -facing * 0.02 };
                let light = (line * lit + glow) * shine * 255.0;
                for v in &mut c {
                    *v += light * (1.0 - *v / 340.0);
                }
                a = (a + light).min(255.0);
                let n = dither(x, y) + 0.5;
                let o = &mut self.px[y as usize * self.w + x as usize];
                let old = [(*o >> 16 & 255) as f32, (*o >> 8 & 255) as f32, (*o & 255) as f32];
                let oa = (*o >> 24) as f32;
                let fa = (oa + (a - oa) * cov + 0.5).min(255.0);
                let m = |i: usize| (old[i] + (c[i] - old[i]) * cov + n).clamp(0.0, fa) as u32;
                *o = (fa as u32) << 24 | m(0) << 16 | m(1) << 8 | m(2);
            }
        }
    }
}

/// The pixels a rectangle reaches.
fn around(r: Rect, s: f32) -> Clip {
    Clip { x0: (r.x * s).floor() as i32, y0: (r.y * s).floor() as i32, x1: (r.right() * s).ceil() as i32, y1: (r.bottom() * s).ceil() as i32 }
}

fn tint_sum(s: Sum, tint: (Color, Color)) -> Sum {
    Fill::Down(tint.0, tint.1).sum(s.and(7))
}

wide! {
    /// The even middle of a pane, where it neither bends nor shines.
    inside(row: &mut [u32], beneath: &[[f32; 4]], x: i32, y: i32, gx: i32, ta: f32, tint: [f32; 3]) {
        let last = beneath.len() - 1;
        let keep = 1.0 - ta;
        let mut i = 0;
        while i < row.len() {
            // All that lie between the same two of the copy.
            let at = ((x + i as i32 - gx) as f32 + 0.5) / DOWN as f32 - 0.5;
            let first = at.max(0.0) as usize;
            let run = if at < 0.0 { 1 } else { ((first + 1) * DOWN + DOWN / 2) as i32 - (x + i as i32 - gx) }.clamp(1, (row.len() - i) as i32) as usize;
            let (a, b) = (beneath[first.min(last)], beneath[(first + 1).min(last)]);
            for (j, o) in row[i..i + run].iter_mut().enumerate() {
                let fx = (at.max(0.0) - first as f32) + j as f32 / DOWN as f32;
                let q: [f32; 4] = std::array::from_fn(|c| a[c] + (b[c] - a[c]) * fx);
                let grey = 0.3 * q[1] + 0.59 * q[2] + 0.11 * q[3];
                let n = noise(x + (i + j) as i32, y) as f32 / 256.0;
                let fa = (q[0] * keep + ta * 255.0 + 0.5).min(255.0);
                let m = |c: usize| (((grey + (q[c + 1] - grey) * 1.45).clamp(0.0, 255.0) * keep + tint[c]) + n).clamp(0.0, fa) as i32 as u32;
                *o = (fa as i32 as u32) << 24 | m(0) << 16 | m(1) << 8 | m(2);
            }
            i += run;
        }
    }
}
