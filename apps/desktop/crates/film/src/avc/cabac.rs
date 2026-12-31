//! Numbers packed closer than a bit each, by how likely every bit was so far.

use super::tables::{FALL, FIRST, LESS};

pub const STATES: usize = 460;

pub struct Cabac<'a> {
    data: &'a [u8],
    at: usize,
    /// What is read and not used up: nine bits and `bits` more.
    low: u64,
    bits: u32,
    range: u32,
    /// How likely every kind of bit is, times two, and the likelier bit.
    state: [u8; STATES],
}

impl<'a> Cabac<'a> {
    /// `which` is 0 for slices of the first kind, or one more than the number in the slice.
    pub fn new(data: &'a [u8], at: usize, which: usize, qp: i32) -> Cabac<'a> {
        let mut state = [0; STATES];
        for (s, &(m, n)) in state.iter_mut().zip(&FIRST[which]) {
            let v = (((m as i32 * qp.clamp(0, 51)) >> 4) + n as i32).clamp(1, 126);
            *s = if v <= 63 { (63 - v) as u8 * 2 } else { (v - 64) as u8 * 2 + 1 };
        }
        let mut c = Cabac { data, at, low: 0, bits: 0, range: 0, state };
        c.start(at);
        c
    }

    /// Begins anew at a byte.
    fn start(&mut self, at: usize) {
        self.at = at;
        self.range = 510;
        self.low = 0;
        self.fill();
        self.bits = 32 - 9;
    }

    #[inline]
    fn fill(&mut self) {
        let next = match self.data.get(self.at..self.at + 4) {
            Some(b) => u32::from_be_bytes(b.try_into().unwrap()),
            None => {
                let mut b = [0; 4];
                if let Some(rest) = self.data.get(self.at..) {
                    b[..rest.len()].copy_from_slice(rest);
                }
                u32::from_be_bytes(b)
            }
        };
        self.at += 4;
        self.low = self.low << 32 | next as u64;
        self.bits += 32;
    }

    /// Whether more was read than there is.
    pub fn over(&self) -> bool {
        self.at > self.data.len() + 16
    }

    #[inline]
    pub fn bit(&mut self, which: usize) -> bool {
        let state = &mut self.state[which];
        let s = *state;
        let less = LESS[(s >> 1) as usize & 63][(self.range >> 6) as usize & 3] as u32;
        self.range -= less;
        let line = (self.range as u64) << self.bits;
        let bit = if self.low < line {
            *state = if s < 124 { s + 2 } else { s };
            s & 1
        } else {
            self.low -= line;
            self.range = less;
            *state = if s < 2 { s ^ 1 } else { FALL[(s >> 1) as usize & 63] << 1 | (s & 1) };
            s & 1 ^ 1
        };
        let shift = self.range.leading_zeros() - 23;
        self.range <<= shift;
        self.take(shift);
        bit == 1
    }

    #[inline]
    fn take(&mut self, n: u32) {
        self.bits -= n;
        if self.bits < 16 {
            self.fill();
        }
    }

    /// A bit as likely as not.
    #[inline]
    pub fn even(&mut self) -> bool {
        self.take(1);
        let line = (self.range as u64) << self.bits;
        let one = self.low >= line;
        if one {
            self.low -= line;
        }
        one
    }

    /// Whether this is the end, of a slice or before bare pixels.
    pub fn end(&mut self) -> bool {
        self.range -= 2;
        if self.low >= (self.range as u64) << self.bits {
            return true;
        }
        let shift = self.range.leading_zeros() - 23;
        self.range <<= shift;
        self.take(shift);
        false
    }

    /// `n` bytes as they are, after an end, and begins anew behind them.
    pub fn bare(&mut self, n: usize) -> Option<&'a [u8]> {
        // The last bit taken in is the one that ends it.
        let at = (self.at * 8 - self.bits as usize).div_ceil(8);
        let b = self.data.get(at..at + n)?;
        self.start(at + n);
        Some(b)
    }
}
