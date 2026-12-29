//! Finding a word in much text, many letters at a time.

/// A word to look for. Small and capital letters of ASCII are the same.
pub struct Word {
    word: Vec<u8>,
    /// Its two rarest letters, as places in the word. Text without them there
    /// is passed over quickly.
    a: usize,
    b: usize,
}

/// How common a letter is in names and texts, from what is seen most.
const COMMON: &[u8] = b"zqjxkvwybgpfm98765u43hd2cl10norsiat_-/e. ";

fn rank(c: u8) -> usize {
    COMMON.iter().position(|x| *x == c).map_or(0, |i| i + 1)
}

/// What makes a capital letter small, for a letter.
fn case(c: u8) -> u8 {
    if c.is_ascii_lowercase() { 0x20 } else { 0 }
}

impl Word {
    /// `word` in small letters, and not empty.
    pub fn new(word: &[u8]) -> Word {
        let mut by: Vec<usize> = (0..word.len()).collect();
        by.sort_by_key(|i| rank(word[*i]));
        let a = by.first().copied().unwrap_or(0);
        Word { word: word.to_vec(), a, b: by.iter().copied().find(|i| word[*i] != word[a]).unwrap_or(word.len().max(1) - 1) }
    }

    pub fn len(&self) -> usize {
        self.word.len()
    }

    pub fn is_empty(&self) -> bool {
        self.word.is_empty()
    }

    /// Whether it begins with a sign, as ".rs" or "=5". Such a word needs
    /// nothing before it to stand on its own.
    pub fn is_sign(&self) -> bool {
        self.word.first().is_some_and(u8::is_ascii_punctuation)
    }

    pub fn is_at(&self, text: &[u8], i: usize) -> bool {
        text.get(i..i + self.word.len()).is_some_and(|t| t.eq_ignore_ascii_case(&self.word))
    }

    pub fn is_in(&self, text: &[u8]) -> bool {
        self.find(text, 0).is_some()
    }

    /// Where it is first, from there on.
    pub fn find(&self, text: &[u8], from: usize) -> Option<usize> {
        if self.word.is_empty() {
            return None;
        }
        // Where the word can begin.
        let end = (text.len() + 1).checked_sub(self.word.len())?;
        let mut i = from;
        let last = end.saturating_sub(STEP - 1);
        while i < last {
            // SAFETY: both places are in the word, and the word fits at all of
            // the places from here to `i + STEP - 1`.
            let mut hits = unsafe { step(text.as_ptr().add(i), self.a, self.b, self.word[self.a], self.word[self.b]) };
            while hits != 0 {
                let at = i + (hits.trailing_zeros() / BITS) as usize;
                if self.is_at(text, at) {
                    return Some(at);
                }
                hits &= hits - 1;
            }
            i += STEP;
        }
        let (a, ca) = (self.word[self.a], case(self.word[self.a]));
        (i..end).find(|i| text[i + self.a] | ca == a && self.is_at(text, *i))
    }
}

/// How many places are looked at together.
const STEP: usize = 16;
/// How many bits of the answer stand for one place, of which one is set.
#[cfg(not(target_arch = "aarch64"))]
const BITS: u32 = 1;
#[cfg(target_arch = "aarch64")]
const BITS: u32 = 4;

/// At which of the next places both letters are where they belong.
#[cfg(target_arch = "x86_64")]
#[inline(always)]
unsafe fn step(p: *const u8, a: usize, b: usize, ca: u8, cb: u8) -> u64 {
    use std::arch::x86_64::*;
    // SAFETY: the caller lets us read here, and every such processor can.
    unsafe {
        let has = |at: usize, c: u8| {
            let t = _mm_loadu_si128(p.add(at).cast());
            _mm_cmpeq_epi8(_mm_or_si128(t, _mm_set1_epi8(case(c) as i8)), _mm_set1_epi8(c as i8))
        };
        _mm_movemask_epi8(_mm_and_si128(has(a, ca), has(b, cb))) as u32 as u64
    }
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
unsafe fn step(p: *const u8, a: usize, b: usize, ca: u8, cb: u8) -> u64 {
    use std::arch::aarch64::*;
    // SAFETY: as above.
    unsafe {
        let has = |at: usize, c: u8| vceqq_u8(vorrq_u8(vld1q_u8(p.add(at)), vdupq_n_u8(case(c))), vdupq_n_u8(c));
        let both = vandq_u8(has(a, ca), has(b, cb));
        vget_lane_u64::<0>(vreinterpret_u64_u8(vshrn_n_u16::<4>(vreinterpretq_u16_u8(both)))) & 0x1111_1111_1111_1111
    }
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
#[inline(always)]
unsafe fn step(p: *const u8, a: usize, b: usize, ca: u8, cb: u8) -> u64 {
    // SAFETY: as above.
    (0..STEP).fold(0, |m, i| unsafe { m | u64::from(*p.add(i + a) | case(ca) == ca && *p.add(i + b) | case(cb) == cb) << i })
}

#[cfg(test)]
mod tests {
    use super::Word;

    #[test]
    fn a_word_is_found_wherever_it_is() {
        for word in ["kite", "e", "ko", "a.b", "[x]", "über", "a longer one with words"] {
            let w = Word::new(word.as_bytes());
            for before in 0..40 {
                for after in [0, 1, 15, 16, 40] {
                    let text = format!("{}{}{}", "-".repeat(before), word.to_ascii_uppercase(), "-".repeat(after));
                    assert_eq!(w.find(text.as_bytes(), 0), Some(before), "{word} in {text}");
                    assert_eq!(w.find(text.as_bytes(), before + 1), None, "{word} in {text}");
                    assert_eq!(w.find(&text.as_bytes()[..text.len() - after - 1], 0), None, "{word} cut off");
                }
            }
        }
        let w = Word::new(b"[a");
        assert!(!w.is_in(b"{a {A") && w.is_in(b"{a [A") && !w.is_in(b""));
        assert_eq!((w.find(b"[a", 5), Word::new(b"").find(b"x", 0)), (None, None));
    }

    /// The same places as looking one by one gives.
    #[test]
    fn nothing_is_passed_over() {
        let mut n = 7u32;
        let text: Vec<u8> = (0..5000).map(|_| {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
            b"abAB.\n"[(n >> 16) as usize % 6]
        }).collect();
        for word in [&b"ab"[..], b"aab", b"a.b", b"bbab", b".\na"] {
            let w = Word::new(word);
            let (mut all, mut i) = (Vec::new(), 0);
            while let Some(at) = w.find(&text, i) {
                all.push(at);
                i = at + 1;
            }
            let slow: Vec<usize> = (0..=text.len() - word.len()).filter(|i| text[*i..i + word.len()].eq_ignore_ascii_case(word)).collect();
            assert!(slow.len() > 5 && all == slow);
        }
    }
}
