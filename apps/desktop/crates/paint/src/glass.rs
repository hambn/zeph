//! Glass inside the window: whatever is already drawn under a surface is
//! blurred, bent at the rim and lit from above. The desktop behind the window
//! is blurred by the compositor; this handles our own content.

use crate::canvas::{Canvas, Color, Fill, Rect, dither, round_distance};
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

struct Small {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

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

    /// Three box blurs, close enough to a Gaussian.
    fn blur(&mut self, radius: usize) {
        if radius == 0 {
            return;
        }
        let mut tmp = vec![[0f32; 4]; self.w.max(self.h)];
        for _ in 0..3 {
            for y in 0..self.h {
                box_blur(&mut self.px[y * self.w..], 1, self.w, radius, &mut tmp);
            }
            for x in 0..self.w {
                box_blur(&mut self.px[x..], self.w, self.h, radius, &mut tmp);
            }
        }
    }
}

fn box_blur(px: &mut [[f32; 4]], step: usize, n: usize, r: usize, tmp: &mut [[f32; 4]]) {
    let k = 1.0 / (2 * r + 1) as f32;
    let at = |i: isize| px[i.clamp(0, n as isize - 1) as usize * step];
    let mut sum = [0f32; 4];
    for i in -(r as isize)..=r as isize {
        let p = at(i);
        for c in 0..4 {
            sum[c] += p[c];
        }
    }
    for (i, t) in tmp.iter_mut().enumerate().take(n) {
        *t = sum.map(|v| v * k);
        let (a, b) = (at(i as isize + r as isize + 1), at(i as isize - r as isize));
        for c in 0..4 {
            sum[c] += a[c] - b[c];
        }
    }
    for (i, t) in tmp.iter().enumerate().take(n) {
        px[i * step] = *t;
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
        let s = self.scale;
        let (hw, hh) = (r.w * s / 2.0, r.h * s / 2.0);
        let (cx, cy) = (r.x * s + hw, r.y * s + hh);
        let rad = (radius * s).min(hw).min(hh);
        let wide = (e.width * s).min(hw).min(hh).max(1.0);
        let (x0, x1) = (((cx - hw).floor() as i32).max(self.clip.x0), ((cx + hw).ceil() as i32).min(self.clip.x1));
        let (y0, y1) = (((cy - hh).floor() as i32).max(self.clip.y0), ((cy + hh).ceil() as i32).min(self.clip.y1));
        let inner = wide.max(rad).ceil() as i32 + 1;
        let k = self.opacity * 255.0;
        for y in y0..y1 {
            let near = (y - y0).min(y1 - 1 - y) <= inner;
            let mut x = x0;
            while x < x1 {
                // Between the sides there is nothing to light.
                if !near && x == x0 + inner && x1 - inner > x {
                    x = x1 - inner;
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
        let s = self.scale;
        let (hw, hh) = (r.w * s / 2.0, r.h * s / 2.0);
        let (cx, cy) = (r.x * s + hw, r.y * s + hh);
        let rad = (radius * s).min(hw).min(hh);
        let (x0, x1) = (((cx - hw).ceil() as i32).max(self.clip.x0), ((cx + hw) as i32).min(self.clip.x1));
        for y in ((cy - hh).ceil() as i32).max(self.clip.y0)..((cy + hh) as i32).min(self.clip.y1) {
            let deep = (y as f32 + 0.5 - cy).abs() - hh + rad;
            let cut = if deep > 0.0 { (rad - (rad * rad - deep * deep).max(0.0).sqrt()).ceil() as i32 } else { 0 };
            let (a, b) = (x0.max((cx - hw).ceil() as i32 + cut), x1.min((cx + hw) as i32 - cut));
            // Noise that looks the same in every direction.
            let mut n = (y as u32).wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
            for x in a..b.max(a) {
                n = n.wrapping_mul(1_664_525).wrapping_add(x as u32 | 1);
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
        const DOWN: usize = 4;
        let margin = (g.blur * s).ceil() as i32;
        let (x0, y0) = ((r.x * s).floor() as i32, (r.y * s).floor() as i32);
        let (x1, y1) = ((r.right() * s).ceil() as i32, (r.bottom() * s).ceil() as i32);
        // A quarter-size copy of what is underneath.
        let (gx, gy) = ((x0 - margin).max(0), (y0 - margin).max(0));
        let (ex, ey) = ((x1 + margin).min(self.w as i32), (y1 + margin).min(self.h as i32));
        if ex <= gx || ey <= gy {
            return;
        }
        let (sw, sh) = (((ex - gx) as usize).div_ceil(DOWN), ((ey - gy) as usize).div_ceil(DOWN));
        let mut small = Small { w: sw, h: sh, px: vec![[0.0; 4]; sw * sh] };
        for y in 0..sh {
            for x in 0..sw {
                let mut a = [0u32; 4];
                let mut n = 0;
                for dy in 0..DOWN {
                    let py = gy as usize + y * DOWN + dy;
                    if py >= ey as usize {
                        break;
                    }
                    for dx in 0..DOWN {
                        let px = gx as usize + x * DOWN + dx;
                        if px >= ex as usize {
                            break;
                        }
                        let p = self.px[py * self.w + px];
                        a[0] += p >> 24;
                        a[1] += p >> 16 & 255;
                        a[2] += p >> 8 & 255;
                        a[3] += p & 255;
                        n += 1;
                    }
                }
                small.px[y * sw + x] = a.map(|v| v as f32 / n.max(1) as f32);
            }
        }
        small.blur(((g.blur * s / DOWN as f32) / 2.2).round().max(1.0) as usize);

        let (hw, hh) = (r.w * s / 2.0, r.h * s / 2.0);
        let (cx, cy) = (r.x * s + hw, r.y * s + hh);
        let rad = (g.radius * s).min(hw).min(hh);
        let rim = (rim * s).min(hw).min(hh);
        let bend = bend * s;
        let (t0, t1) = (tint.0.channels(), tint.1.channels());
        let k = self.opacity;
        for y in y0.max(self.clip.y0)..y1.min(self.clip.y1) {
            let t = ((y as f32 + 0.5 - r.y * s) / (r.h * s)).clamp(0.0, 1.0);
            let ta = (t0[3] + (t1[3] - t0[3]) * t) / 255.0;
            let tint: [f32; 3] = std::array::from_fn(|i| (t0[i] + (t1[i] - t0[i]) * t) * ta);
            for x in x0.max(self.clip.x0)..x1.min(self.clip.x1) {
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
