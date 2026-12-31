//! All the text in a picture.

use super::find::{Found, lines};
use super::line::{Gray, HIGH, Line};
use super::signs::{Signs, likeliest};
use crate::runtime::{Net, Table};

/// So much is looked at at once, however large the picture is, and so much of
/// it only to know what is around. Larger parts take more memory and find no more.
const TILE: (usize, usize) = (704, 512);
const AROUND: usize = 64;
/// Lines longer than this are read in parts.
const LONG: usize = 2400;
/// What is less sure than this is not text, or not to be read.
const LEAST: f32 = 0.6;
/// From here on, there is no need to ask another reader.
const SURE: f32 = 0.95;

/// A network that reads lines, and the signs it knows.
pub struct Reader {
    net: Net,
    signs: Signs,
}

impl Reader {
    pub fn new(net: &[u8], about: &str) -> Result<Reader, String> {
        let signs = Signs::read(about).ok_or("The list of signs could not be read")?;
        Ok(Reader { net: Net::new(net)?, signs })
    }

    /// Run a tiny probe tensor through the network to confirm it executes
    /// cleanly and its output class count matches the character dictionary.
    pub fn verify(&self) -> Result<(), String> {
        let probe = Table::picture(3, HIGH, 64, vec![0.0; 3 * HIGH * 64]);
        let out = self.net.run(probe);
        let classes = out.dims.last().copied().unwrap_or(0);
        if classes != self.signs.count() {
            return Err(format!("model outputs {classes} classes, but dictionary has {} entries", self.signs.count()));
        }
        Ok(())
    }

    fn read(&self, strip: &Gray) -> (String, f32) {
        let mut out = Vec::new();
        for (from, to) in parts(strip) {
            let mut a = Vec::with_capacity(HIGH * (to - from) * 3);
            for row in strip.px.chunks_exact(strip.w) {
                a.extend(row[from..to].iter().flat_map(|p| [f32::from(*p) / 127.5 - 1.0; 3]));
            }
            let t = self.net.run(Table::picture(3, HIGH, to - from, a));
            assert_eq!(t.dims.last(), Some(&self.signs.count()), "the signs are of another network");
            out.extend(likeliest(t.numbers(), self.signs.count()));
        }
        let sure = out.iter().map(|s| s.1).sum::<f32>() / out.len().max(1) as f32;
        (self.signs.text(&out), sure)
    }
}

pub struct Eyes {
    finder: Net,
    /// The first is asked first, and the others when it is not sure.
    readers: Vec<Reader>,
}

/// A line that was read.
#[derive(Clone, Debug)]
pub struct Seen {
    pub line: Line,
    pub text: String,
    /// How sure each sign was on average, from 0 to 1.
    pub sure: f32,
}

impl Eyes {
    pub fn new(finder: &[u8], readers: Vec<Reader>) -> Result<Eyes, String> {
        Ok(Eyes { finder: Net::new(finder)?, readers })
    }

    /// Every line, in the order they are read in. Ends early when it is `over`.
    pub fn look(&self, g: &Gray, over: &dyn Fn() -> bool) -> Vec<Seen> {
        let mut out = Vec::new();
        for f in self.find(g, over) {
            if over() {
                break;
            }
            out.extend(self.read(g, &f.line));
        }
        in_order(out)
    }

    /// Where lines are.
    pub fn find(&self, g: &Gray, over: &dyn Fn() -> bool) -> Vec<Found> {
        if g.w < 8 || g.h < 8 {
            return Vec::new();
        }
        let mut at = vec![0u8; g.w * g.h];
        // Where each part begins, and what of it counts.
        let along = |n: usize, tile: usize| {
            let step = tile - 2 * AROUND;
            (0..n.saturating_sub(2 * AROUND).div_ceil(step).max(1)).map(move |i| {
                let from = i * step;
                let to = (from + tile).min(n);
                (from, to, if i == 0 { 0 } else { from + AROUND }, if to == n { n } else { to - AROUND })
            })
        };
        const EVEN: [(f32, f32); 3] = [(0.485, 0.229), (0.456, 0.224), (0.406, 0.225)];
        let even: [[f32; 3]; 256] = std::array::from_fn(|v| EVEN.map(|(m, s)| (v as f32 / 255.0 - m) / s));
        for (y0, y1, top, bottom) in along(g.h, TILE.1) {
            for (x0, x1, left, right) in along(g.w, TILE.0) {
                if over() {
                    return Vec::new();
                }
                // One without anything in it is not worth it.
                let rows = (y0..y1).map(|y| &g.px[y * g.w + x0..y * g.w + x1]);
                let (lo, hi) = rows.flatten().fold((255u8, 0u8), |m, v| (m.0.min(*v), m.1.max(*v)));
                if hi - lo < 16 {
                    continue;
                }
                let (w, h) = ((x1 - x0).next_multiple_of(32), (y1 - y0).next_multiple_of(32));
                let mut a = Vec::with_capacity(w * h * 3);
                for y in 0..h {
                    let row = &g.px[(y0 + y).min(y1 - 1) * g.w..][..g.w];
                    // The edge goes on where there is no more picture.
                    a.extend((x0..x0 + w).flat_map(|x| even[row[x.min(x1 - 1)] as usize]));
                }
                let t = self.finder.run(Table::picture(3, h, w, a));
                assert_eq!(t.dims, [1, 1, h, w]);
                for y in top..bottom {
                    let row = &t.numbers()[(y - y0) * w..][left - x0..right - x0];
                    at[y * g.w + left..y * g.w + right].iter_mut().zip(row).for_each(|(o, v)| *o = (v * 255.0) as u8);
                }
            }
        }
        lines(&at, g.w)
    }

    /// Read one line. None when there is nothing in it.
    pub fn read(&self, g: &Gray, l: &Line) -> Option<Seen> {
        let ask = |l: &Line| {
            let strip = g.cut(l, l.width());
            let mut best = (String::new(), 0.0);
            for r in &self.readers {
                let now = r.read(&strip);
                if now.1 > best.1 {
                    best = now;
                }
                if best.1 > SURE {
                    break;
                }
            }
            best
        };
        let (mut line, mut best) = (*l, ask(l));
        // One that goes down may as well go up.
        if l.way.0 < 0.5 && best.1 < SURE {
            let other = ask(&l.turned());
            if other.1 > best.1 {
                (line, best) = (l.turned(), other);
            }
        }
        let (text, sure) = best;
        (sure > LEAST && text.chars().any(char::is_alphanumeric)).then_some(Seen { line, text, sure })
    }
}

/// Where to part a line that is very long: between two words, if possible.
fn parts(strip: &Gray) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    while strip.w - from > LONG {
        // How much the points of a few columns differ.
        let much = |x: usize| {
            let v = || strip.px.chunks_exact(strip.w).flat_map(move |r| &r[x..x + 8]);
            v().max().unwrap_or(&0) - v().min().unwrap_or(&0)
        };
        let at = (from + LONG * 3 / 4..from + LONG - 8).step_by(2).min_by_key(|x| much(*x)).unwrap_or(from + LONG) + 4;
        out.push((from, at));
        from = at;
    }
    out.push((from, strip.w));
    out
}

/// Lines that stand below each other belong together; those from the top come
/// first. A paper with two columns is read one after the other.
fn in_order(mut all: Vec<Seen>) -> Vec<Seen> {
    all.sort_by(|a, b| a.line.around().1.total_cmp(&b.line.around().1));
    let mut blocks: Vec<Vec<Seen>> = Vec::new();
    for s in all {
        let (x0, y0, x1, y1) = s.line.around();
        let tall = y1 - y0;
        let above = blocks.iter_mut().filter(|b| {
            let l = b[b.len() - 1].line.around();
            let high = l.3 - l.1;
            y0 - l.3 < 0.9 * tall && y0 - l.1 > 0.5 * high && l.0 < x1 && x0 < l.2 && tall < 1.6 * high && high < 1.6 * tall
        });
        // The one that begins or ends at the same place.
        let off = |b: &Vec<Seen>| {
            let l = b[b.len() - 1].line.around();
            (l.0 - x0).abs().min((l.2 - x1).abs())
        };
        match above.min_by(|a, b| off(a).total_cmp(&off(b))) {
            Some(b) => b.push(s),
            None => blocks.push(vec![s]),
        }
    }
    blocks.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(x0: f32, y: f32, x1: f32, text: &str) -> Seen {
        Seen { line: Line { middle: ((x0 + x1) / 2.0, y), way: (1.0, 0.0), long: x1 - x0, high: 16.0 }, text: text.into(), sure: 1.0 }
    }

    #[test]
    fn columns_one_after_the_other() {
        let v = vec![seen(0.0, 10.0, 90.0, "a"), seen(100.0, 11.0, 190.0, "c"), seen(0.0, 30.0, 90.0, "b"), seen(100.0, 31.0, 160.0, "d"), seen(0.0, 100.0, 190.0, "e")];
        assert_eq!(in_order(v).iter().map(|s| s.text.as_str()).collect::<String>(), "abcde");
    }

    #[test]
    fn long_ones_in_parts() {
        let w = 6000;
        let mut g = Gray { w, h: HIGH, px: (0..w * HIGH).map(|i| (i % 251) as u8).collect() };
        (0..HIGH).for_each(|y| g.px[y * w + 2000..][..12].fill(200));
        let p = parts(&g);
        assert!(p[0].0 == 0 && (2000..2012).contains(&p[0].1) && p.windows(2).all(|p| p[0].1 == p[1].0) && p.last().unwrap().1 == w && p.iter().all(|p| p.1 - p.0 <= LONG));
    }
}
