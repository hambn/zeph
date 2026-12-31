//! A line of text in a picture, and taking it out for reading.

/// A picture without colours.
#[derive(Clone, Default)]
pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// Where a line is: its middle, which way it goes (one long), and how long and
/// how high it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub middle: (f32, f32),
    pub way: (f32, f32),
    pub long: f32,
    pub high: f32,
}

/// How high lines are for the networks that read them.
pub const HIGH: usize = 48;

impl Line {
    /// The box around it: left, top, right, bottom.
    pub fn around(&self) -> (f32, f32, f32, f32) {
        let (l, h) = (self.long / 2.0, self.high / 2.0);
        let (x, y) = ((self.way.0 * l).abs() + (self.way.1 * h).abs(), (self.way.1 * l).abs() + (self.way.0 * h).abs());
        (self.middle.0 - x, self.middle.1 - y, self.middle.0 + x, self.middle.1 + y)
    }

    /// How wide it is once it is taken out.
    pub fn width(&self) -> usize {
        ((self.long * HIGH as f32 / self.high.max(1.0)).ceil() as usize).max(8)
    }

    /// The same seen from the other side.
    pub fn turned(&self) -> Line {
        Line { way: (-self.way.0, -self.way.1), ..*self }
    }
}

impl Gray {
    /// Convert premultiplied ARGB pixels to grayscale, compositing transparency
    /// on white for dark strokes or black for bright strokes.
    pub fn from_argb(w: usize, h: usize, px: &[u32]) -> Gray {
        let light = |c: u32| ((c >> 16 & 255) * 77 + (c >> 8 & 255) * 150 + (c & 255) * 29) >> 8;
        let clear = px.iter().any(|c| c >> 24 < 255);
        let (all, bright) = if clear { px.iter().fold((0u64, 0u64), |s, c| (s.0 + u64::from(c >> 24), s.1 + u64::from(light(*c)))) } else { (0, 0) };
        let ground = if clear && bright * 3 > all * 2 { 0 } else { 255 };
        let out = px.iter().map(|c| (light(*c) + (255 - (c >> 24)) * ground / 255).min(255) as u8).collect();
        Gray { w, h, px: out }
    }

    /// Extract a clamped rectangular sub-image.
    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Gray {
        let x0 = x.min(self.w);
        let y0 = y.min(self.h);
        let x1 = x.saturating_add(w).min(self.w);
        let y1 = y.saturating_add(h).min(self.h);
        let (cw, ch) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        let mut px = Vec::with_capacity(cw * ch);
        for row in y0..y1 {
            px.extend_from_slice(&self.px[row * self.w + x0..row * self.w + x1]);
        }
        Gray { w: cw, h: ch, px }
    }

    /// The line, straight and `HIGH` high.
    pub fn cut(&self, l: &Line, width: usize) -> Gray {
        let mut out = Gray { w: width, h: HIGH, px: vec![0; HIGH * width] };
        if self.w == 0 || self.h == 0 {
            return out;
        }
        let (dx, dy) = l.way;
        let (along, down) = (l.long / width as f32, l.high / HIGH as f32);
        // Of large letters, several points make up one.
        let (na, nd) = ((along.ceil() as usize).clamp(1, 6), (down.ceil() as usize).clamp(1, 6));
        let part = 1.0 / (na * nd) as f32;
        for (v, row) in out.px.chunks_exact_mut(width).enumerate() {
            for (u, o) in row.iter_mut().enumerate() {
                let mut sum = 0.5;
                for j in 0..nd {
                    let t = (v as f32 + (j as f32 + 0.5) / nd as f32) * down - l.high / 2.0;
                    for i in 0..na {
                        let s = (u as f32 + (i as f32 + 0.5) / na as f32) * along - l.long / 2.0;
                        sum += self.at(l.middle.0 + s * dx - t * dy, l.middle.1 + s * dy + t * dx) * part;
                    }
                }
                *o = sum as u8;
            }
        }
        out
    }

    /// Between the four pixels around, whose middles are at a half.
    #[inline]
    fn at(&self, x: f32, y: f32) -> f32 {
        let (x, y) = ((x - 0.5).clamp(0.0, (self.w - 1) as f32), (y - 0.5).clamp(0.0, (self.h - 1) as f32));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let p = |x: usize, y: usize| self.px[y * self.w + x] as f32;
        let (a, b) = (p(x0, y0) + (p(x1, y0) - p(x0, y0)) * fx, p(x0, y1) + (p(x1, y1) - p(x0, y1)) * fx);
        a + (b - a) * fy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_out_a_line_that_goes_up() {
        // A white picture with a black bar from the bottom to the top.
        let mut g = Gray { w: 100, h: 300, px: vec![255; 30_000] };
        for y in 50..250 {
            g.px[y * 100 + 40..y * 100 + 60].fill(0);
        }
        // A mark at its upper end.
        for y in 50..60 {
            g.px[y * 100 + 40..y * 100 + 60].fill(128);
        }
        let l = Line { middle: (50.0, 150.0), way: (0.0, -1.0), long: 200.0, high: 20.0 };
        assert_eq!(l.around(), (40.0, 50.0, 60.0, 250.0));
        let c = g.cut(&l, l.width());
        assert_eq!((c.w, c.h), (480, HIGH));
        assert!(c.px[24 * 480 + 5] < 3 && (c.px[24 * 480 + 470] as i32 - 128).abs() < 3);
        let c = g.cut(&l.turned(), 480);
        assert!((c.px[24 * 480 + 5] as i32 - 128).abs() < 3);
    }
}
