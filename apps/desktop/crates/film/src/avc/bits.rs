//! Reading bits, and the numbers written with as many bits as they need.

/// The bytes of a unit without those put in so that no start of a unit appears inside.
pub fn plain(unit: &[u8], out: &mut Vec<u8>) {
    out.clear();
    let mut zeros = 0;
    for &b in unit {
        if zeros >= 2 && b == 3 {
            zeros = 0;
            continue;
        }
        zeros = if b == 0 { zeros + 1 } else { 0 };
        out.push(b);
    }
}

/// Past the end there are only zeros, and `over` says so.
#[derive(Clone)]
pub struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8]) -> Bits<'a> {
        Bits { data, at: 0 }
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn over(&self) -> bool {
        self.at > self.data.len() * 8
    }

    /// The next 32 bits, without going on.
    #[inline]
    pub fn peek(&self) -> u32 {
        let from = self.at >> 3;
        let word = match self.data.get(from..from + 8) {
            Some(b) => u64::from_be_bytes(b.try_into().unwrap()),
            None => {
                let mut b = [0; 8];
                if let Some(rest) = self.data.get(from..) {
                    b[..rest.len()].copy_from_slice(rest);
                }
                u64::from_be_bytes(b)
            }
        };
        ((word << (self.at & 7)) >> 32) as u32
    }

    #[inline]
    pub fn skip(&mut self, n: u32) {
        self.at += n as usize;
    }

    /// Up to 32 bits.
    #[inline]
    pub fn get(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let v = self.peek() >> (32 - n);
        self.skip(n);
        v
    }

    #[inline]
    pub fn flag(&mut self) -> bool {
        self.get(1) == 1
    }

    /// A number from 0 up: as many zeros as there are bits after the one.
    #[inline]
    pub fn ue(&mut self) -> u32 {
        let zeros = self.peek().leading_zeros();
        if zeros >= 32 {
            // No number is that long. Going past the end tells the reader.
            self.at = self.data.len() * 8 + 1;
            return 0;
        }
        self.skip(zeros + 1);
        ((1u64 << zeros) - 1) as u32 + self.get(zeros)
    }

    /// A number of either sign: 0, 1, -1, 2, -2 and so on.
    #[inline]
    pub fn se(&mut self) -> i32 {
        let v = self.ue();
        if v & 1 == 1 { (v >> 1) as i32 + 1 } else { -((v >> 1) as i32) }
    }

    pub fn align(&mut self) {
        self.at = (self.at + 7) & !7;
    }

    /// Whether anything comes before the bit that ends the unit.
    pub fn more(&self) -> bool {
        let Some(last) = self.data.iter().rposition(|&b| b != 0) else { return false };
        self.at < last * 8 + 7 - self.data[last].trailing_zeros() as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_any_length() {
        // 1 010 011 00100 00101 1(stop)
        let d = [0b1010_0110, 0b0100_0010, 0b1100_0000];
        let mut b = Bits::new(&d);
        assert_eq!((b.ue(), b.ue(), b.ue(), b.ue()), (0, 1, 2, 3));
        assert!(b.more());
        assert_eq!(b.se(), -2);
        assert!(!b.more() && !b.over());
        b.skip(40);
        assert_eq!((b.get(9), b.ue()), (0, 0));
        assert!(b.over());
    }

    #[test]
    fn bytes_put_in_come_out() {
        let mut out = Vec::new();
        plain(&[0, 0, 3, 1, 0, 0, 3, 0, 0, 3, 3], &mut out);
        assert_eq!(out, [0, 0, 1, 0, 0, 0, 0, 3]);
    }
}
