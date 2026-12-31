//! Yes or no, each with less than a bit if it was to be expected. JBIG2 and
//! JPEG 2000 are both written in this way.

/// How likely the less likely is, where to go on after either, and whether
/// they change places.
const STEPS: [(u16, u8, u8, u8); 47] = [
    (0x5601, 1, 1, 1),
    (0x3401, 2, 6, 0),
    (0x1801, 3, 9, 0),
    (0x0ac1, 4, 12, 0),
    (0x0521, 5, 29, 0),
    (0x0221, 38, 33, 0),
    (0x5601, 7, 6, 1),
    (0x5401, 8, 14, 0),
    (0x4801, 9, 14, 0),
    (0x3801, 10, 14, 0),
    (0x3001, 11, 17, 0),
    (0x2401, 12, 18, 0),
    (0x1c01, 13, 20, 0),
    (0x1601, 29, 21, 0),
    (0x5601, 15, 14, 1),
    (0x5401, 16, 14, 0),
    (0x5101, 17, 15, 0),
    (0x4801, 18, 16, 0),
    (0x3801, 19, 17, 0),
    (0x3401, 20, 18, 0),
    (0x3001, 21, 19, 0),
    (0x2801, 22, 19, 0),
    (0x2401, 23, 20, 0),
    (0x2201, 24, 21, 0),
    (0x1c01, 25, 22, 0),
    (0x1801, 26, 23, 0),
    (0x1601, 27, 24, 0),
    (0x1401, 28, 25, 0),
    (0x1201, 29, 26, 0),
    (0x1101, 30, 27, 0),
    (0x0ac1, 31, 28, 0),
    (0x09c1, 32, 29, 0),
    (0x08a1, 33, 30, 0),
    (0x0521, 34, 31, 0),
    (0x0441, 35, 32, 0),
    (0x02a1, 36, 33, 0),
    (0x0221, 37, 34, 0),
    (0x0141, 38, 35, 0),
    (0x0111, 39, 36, 0),
    (0x0085, 40, 37, 0),
    (0x0049, 41, 38, 0),
    (0x0025, 42, 39, 0),
    (0x0015, 43, 40, 0),
    (0x0009, 44, 41, 0),
    (0x0005, 45, 42, 0),
    (0x0001, 45, 43, 0),
    (0x5601, 46, 46, 0),
];

/// The same for every step with the likely answer as its last bit.
static NEXT: [(u16, u8, u8); 128] = {
    let mut t = [(0x5601, 92, 92); 128];
    let mut i = 0;
    while i < 94 {
        let (qe, more, less, turn) = STEPS[i / 2];
        let mps = (i % 2) as u8;
        t[i] = (qe, more << 1 | mps, less << 1 | (mps ^ turn));
        i += 1;
    }
    t
};

/// What was learnt about one kind of question: a step, and the likely answer.
pub type Seen = u8;

pub struct Mq<'a> {
    b: &'a [u8],
    at: usize,
    a: u32,
    c: u32,
    left: u32,
}

impl<'a> Mq<'a> {
    pub fn new(b: &'a [u8]) -> Mq<'a> {
        let mut m = Mq { b, at: 0, a: 0x8000, c: (b.first().copied().unwrap_or(0xff) as u32) << 16, left: 0 };
        m.byte();
        m.c <<= 7;
        m.left -= 7;
        m
    }

    fn byte(&mut self) {
        let get = |i: usize| self.b.get(i).copied().unwrap_or(0xff) as u32;
        let next = get(self.at + 1);
        if get(self.at) == 0xff {
            if next > 0x8f {
                self.c += 0xff00;
                self.left = 8;
                // Goes on counting, to know how much was made up.
                if self.at >= self.b.len() {
                    self.at += 1;
                }
                return;
            }
            self.c += next << 9;
            self.left = 7;
        } else {
            self.c += next << 8;
            self.left = 8;
        }
        self.at += 1;
    }

    /// Whether it has been read far beyond its end.
    pub fn dry(&self) -> bool {
        self.at > self.b.len() + 64
    }

    #[inline]
    pub fn bit(&mut self, seen: &mut Seen) -> u32 {
        let (qe, more, less) = NEXT[(*seen & 127) as usize];
        let qe = qe as u32;
        let likely = (*seen & 1) as u32;
        self.a -= qe;
        let out;
        if self.c >> 16 < qe {
            if self.a < qe {
                (out, *seen) = (likely, more);
            } else {
                (out, *seen) = (likely ^ 1, less);
            }
            self.a = qe;
        } else {
            self.c -= qe << 16;
            if self.a & 0x8000 != 0 {
                return likely;
            }
            if self.a < qe {
                (out, *seen) = (likely ^ 1, less);
            } else {
                (out, *seen) = (likely, more);
            }
        }
        loop {
            if self.left == 0 {
                self.byte();
            }
            self.a <<= 1;
            self.c <<= 1;
            self.left -= 1;
            if self.a & 0x8000 != 0 {
                return out;
            }
        }
    }
}
