//! Pictures as a fax sends them, in groups 3 and 4: how far black and white
//! go, and where that changed since the row above.

use engine::files::pdf::{Dict, Obj};

/// How the lengths are written, from none on. Those from 64 on count in 64s.
const WHITE: &str = "00110101 000111 0111 1000 1011 1100 1110 1111 10011 10100 00111 01000 001000 000011 110100 110101 101010 101011 0100111 0001100 0001000 0010111 \
    0000011 0000100 0101000 0101011 0010011 0100100 0011000 00000010 00000011 00011010 00011011 00010010 00010011 00010100 00010101 00010110 00010111 00101000 00101001 \
    00101010 00101011 00101100 00101101 00000100 00000101 00001010 00001011 01010010 01010011 01010100 01010101 00100100 00100101 01011000 01011001 01011010 01011011 \
    01001010 01001011 00110010 00110011 00110100 \
    11011 10010 010111 0110111 00110110 00110111 01100100 01100101 01101000 01100111 011001100 011001101 011010010 011010011 011010100 011010101 011010110 011010111 \
    011011000 011011001 011011010 011011011 010011000 010011001 010011010 011000 010011011";
const BLACK: &str = "0000110111 010 11 10 011 0011 0010 00011 000101 000100 0000100 0000101 0000111 00000100 00000111 000011000 0000010111 0000011000 0000001000 \
    00001100111 00001101000 00001101100 00000110111 00000101000 00000010111 00000011000 000011001010 000011001011 000011001100 000011001101 000001101000 000001101001 \
    000001101010 000001101011 000011010010 000011010011 000011010100 000011010101 000011010110 000011010111 000001101100 000001101101 000011011010 000011011011 \
    000001010100 000001010101 000001010110 000001010111 000001100100 000001100101 000001010010 000001010011 000000100100 000000110111 000000111000 000000100111 \
    000000101000 000001011000 000001011001 000000101011 000000101100 000001011010 000001100110 000001100111 \
    0000001111 000011001000 000011001001 000001011011 000000110011 000000110100 000000110101 0000001101100 0000001101101 0000001001010 0000001001011 0000001001100 \
    0000001001101 0000001110010 0000001110011 0000001110100 0000001110101 0000001110110 0000001110111 0000001010010 0000001010011 0000001010100 0000001010101 \
    0000001011010 0000001011011 0000001100100 0000001100101";
const LONG: &str = "00000001000 00000001100 00000001101 000000010010 000000010011 000000010100 000000010101 000000010110 000000010111 000000011100 000000011101 000000011110 \
    000000011111";

pub struct Fax<'a> {
    b: &'a [u8],
    /// In bits.
    at: usize,
    w: usize,
    /// For the next 13 bits: how long, and how many of them say so.
    runs: [Vec<(u16, u8)>; 2],
}

impl<'a> Fax<'a> {
    pub fn new(b: &'a [u8], w: usize) -> Fax<'a> {
        let table = |own: &str| {
            let mut t = vec![(0, 0); 1 << 13];
            for (i, code) in own.split_whitespace().chain(LONG.split_whitespace()).enumerate() {
                let n = code.len();
                let v = usize::from_str_radix(code, 2).unwrap_or(0) << (13 - n);
                t[v..v + (1 << (13 - n))].fill((if i < 64 { i } else { (i - 63) * 64 } as u16, n as u8));
            }
            t
        };
        Fax { b, at: 0, w, runs: [table(WHITE), table(BLACK)] }
    }

    fn peek(&self, n: usize) -> usize {
        let i = self.at / 8;
        let v = (0..4).fold(0u32, |v, k| v << 8 | self.b.get(i + k).copied().unwrap_or(0) as u32);
        (v << (self.at % 8) >> (32 - n)) as usize
    }

    fn over(&self) -> bool {
        self.at >= self.b.len() * 8
    }

    fn run(&mut self, black: bool) -> Option<usize> {
        let mut all = 0;
        loop {
            let (n, bits) = self.runs[black as usize][self.peek(13)];
            if bits == 0 || self.over() {
                return None;
            }
            self.at += bits as usize;
            all += n as usize;
            if n < 64 || all > self.w {
                return Some(all);
            }
        }
    }

    /// Where the colour changes in a row, beginning with white, only from what
    /// is written for it.
    fn alone(&mut self, row: &mut Vec<usize>) -> bool {
        row.clear();
        let (mut x, mut black) = (0, false);
        while x < self.w {
            let Some(n) = self.run(black) else {
                return false;
            };
            x = (x + n).min(self.w);
            change(row, x);
            black = !black;
        }
        true
    }

    /// The same, with the row above.
    pub fn row(&mut self, above: &[usize], row: &mut Vec<usize>) -> bool {
        row.clear();
        let (mut x, mut black, mut i) = (0, false, 0);
        while x < self.w {
            if self.over() {
                return false;
            }
            // The next change above to the other colour.
            while i > 0 && above.get(i - 1).is_none_or(|a| *a > x) {
                i -= 1;
            }
            while above.get(i).is_some_and(|a| *a < x || *a == x && (x > 0 || !row.is_empty())) {
                i += 1;
            }
            if (i % 2 == 1) != black {
                i += 1;
            }
            let get = |i: usize| above.get(i).copied().unwrap_or(self.w);
            let (bits, by) = match self.peek(7) {
                0b1000000.. => (1, 0),
                0b0110000.. => (3, 1),
                0b0100000.. => (3, -1),
                0b0010000.. => {
                    self.at += 3;
                    for _ in 0..2 {
                        let Some(n) = self.run(black) else {
                            return false;
                        };
                        x = (x + n).min(self.w);
                        change(row, x);
                        black = !black;
                    }
                    continue;
                }
                0b0001000.. => {
                    self.at += 4;
                    x = get(i + 1);
                    // Nothing changes here, but it goes on from here.
                    if x == 0 {
                        return false;
                    }
                    continue;
                }
                0b0000110.. => (6, 2),
                0b0000100.. => (6, -2),
                0b0000011 => (7, 3),
                0b0000010 => (7, -3),
                _ => return false,
            };
            self.at += bits;
            let to = get(i) as i64 + by;
            if to < x as i64 {
                return false;
            }
            x = (to as usize).min(self.w);
            change(row, x);
            black = !black;
        }
        true
    }

    /// Goes past the end of a row, if it is written there.
    fn end(&mut self) -> bool {
        let from = self.at;
        while self.peek(12) == 0 && !self.over() {
            self.at += 1;
        }
        if self.peek(12) == 1 {
            self.at += 12;
            return true;
        }
        self.at = from;
        false
    }

    /// How many bytes it took, with what may tell the end.
    pub fn took(&mut self) -> usize {
        if self.peek(24) == 0x001001 {
            self.at += 24;
        }
        self.at.div_ceil(8).min(self.b.len())
    }
}

/// Two changes in one place are none.
fn change(row: &mut Vec<usize>, x: usize) {
    if row.last() == Some(&x) {
        row.pop();
    } else {
        row.push(x);
    }
}

/// Sets the bits that are black.
pub fn paint(row: &[usize], w: usize, out: &mut [u8]) {
    out.fill(0);
    for p in row.chunks(2) {
        let (a, b) = (p[0].min(w), p.get(1).map_or(w, |b| *b).min(w));
        if a >= b {
            continue;
        }
        let (i, j) = (a / 8, (b - 1) / 8);
        let (first, last) = (0xffu8 >> (a % 8), 0xffu8 << (7 - (b - 1) % 8));
        if i == j {
            out[i] |= first & last;
        } else {
            out[i] |= first;
            out[i + 1..j].fill(0xff);
            out[j] |= last;
        }
    }
}

/// The rows, each with a bit for a pixel, until `to` has enough of them.
pub fn read(data: &[u8], with: &Dict, w: usize, h: usize, to: &mut dyn FnMut(&[u8]) -> bool) {
    let number = |name: &str, usual: f64| if let Some(Obj::Number(n)) = with.get(name) { *n } else { usual };
    let yes = |name: &str, usual: bool| with.get(name).map_or(usual, |v| *v == Obj::Word("true".into()));
    let k = number("K", 0.0);
    let wide = (number("Columns", 1728.0).max(1.0) as usize).min(1 << 20);
    let (even, white) = (yes("EncodedByteAlign", false), if yes("BlackIs1", false) { 0 } else { 0xff });
    let mut fax = Fax::new(data, wide);
    let (mut above, mut now) = (Vec::new(), Vec::new());
    let mut out = vec![0u8; wide.max(w).div_ceil(8)];
    for _ in 0..h {
        let mut two = k < 0.0;
        if !two {
            let ends = fax.end();
            if k > 0.0 {
                two = fax.peek(1) == 0;
                fax.at += 1;
            }
            // Twice the end of a row is the end of all.
            if ends && fax.peek(12) == 1 {
                break;
            }
        }
        if even {
            fax.at = fax.at.next_multiple_of(8);
        }
        let good = if two { fax.row(&above, &mut now) } else { fax.alone(&mut now) };
        if !good {
            if k < 0.0 || fax.over() {
                break;
            }
            // On from the next row, with this one as far as it went.
            while !fax.over() && fax.peek(12) != 1 {
                fax.at += 1;
            }
        }
        paint(&now, wide, &mut out);
        out.iter_mut().for_each(|b| *b ^= white);
        if !to(&out[..w.div_ceil(8)]) {
            return;
        }
        std::mem::swap(&mut above, &mut now);
    }
    out.fill(white);
    while to(&out[..w.div_ceil(8)]) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_length_has_its_own_code() {
        for own in [WHITE, BLACK] {
            let all: Vec<&str> = own.split_whitespace().chain(LONG.split_whitespace()).collect();
            assert_eq!(all.len(), 64 + 27 + 13);
            for (i, a) in all.iter().enumerate() {
                assert!(all.iter().enumerate().all(|(j, b)| i == j || !b.starts_with(a)), "{a}");
            }
        }
    }

    #[test]
    fn paints_from_one_change_to_the_next() {
        let mut out = [0u8; 3];
        paint(&[3, 5, 7, 18], 20, &mut out);
        assert_eq!(out, [0b0001_1001, 0xff, 0b1100_0000]);
        paint(&[0], 20, &mut out);
        assert_eq!(out, [0xff, 0xff, 0xf0]);
    }
}
