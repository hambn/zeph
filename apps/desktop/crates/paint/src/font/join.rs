//! Emoji made of several characters: the rules a font has for joining them, and
//! for where the parts go when several glyphs make up one.

use super::Font;
use super::bytes::{i16_at, u16_at, u32_at};
use super::letters::coverage;

impl Font {
    /// The rules used for emoji, in the order they apply: to join, and to place.
    pub(super) fn join_rules(&self) -> [Vec<usize>; 2] {
        let of = |table: &[u8; 4], features: &[&[u8; 4]]| {
            let mut v: Vec<usize> = self.table(table).map_or(Vec::new(), |t| features.iter().flat_map(|f| self.feature(t, f)).collect());
            v.sort_unstable();
            v.dedup();
            v
        };
        [of(b"GSUB", &[b"ccmp"]), of(b"GPOS", &[b"dist", b"mark", b"mkmk"])]
    }

    /// The glyphs that stand for a sequence of them: one picture for all of it,
    /// or several that belong side by side.
    pub fn join(&self, seq: &[u16]) -> Vec<u16> {
        let mut seq = seq.to_vec();
        for &rule in &self.joins[0] {
            let mut i = 0;
            while i < seq.len() {
                i += self.apply(rule, &mut seq, i, 0).unwrap_or(1).max(1);
            }
        }
        seq
    }

    /// Whether the glyphs are drawn as one, with nothing left over.
    pub fn joins(&self, seq: &[u16]) -> bool {
        !seq.contains(&0) && (seq.len() == 1 || !self.join(seq).iter().any(|g| seq.contains(g)))
    }

    /// How far each glyph is moved to the right, and how much room it takes.
    pub(super) fn placed(&self, seq: &[u16]) -> Vec<(f32, f32)> {
        let mut at: Vec<(f32, f32)> = seq.iter().map(|g| (0.0, self.advance(*g))).collect();
        for &rule in &self.joins[1] {
            let mut i = 0;
            while i < seq.len() {
                i += self.shift(rule, seq, &mut at, i, 0).unwrap_or(1).max(1);
            }
        }
        at
    }

    /// The kind of a rule, and where its parts are.
    fn rule(&self, table: &[u8; 4], rule: usize, extension: usize) -> Option<Vec<(usize, usize)>> {
        let d = &self.data[..];
        let t = self.table(table)?;
        let list = t + u16_at(d, t + 8);
        let l = list + u16_at(d, list + 2 + rule * 2);
        let kind = u16_at(d, l);
        let part = |j: usize| {
            let s = l + u16_at(d, l + 6 + j * 2);
            if kind == extension { (u16_at(d, s + 2), s + u32_at(d, s + 4)) } else { (kind, s) }
        };
        Some((0..u16_at(d, l + 4)).map(part).collect())
    }

    /// Apply a rule for joining where it fits at `i`. How many glyphs it led to.
    fn apply(&self, rule: usize, seq: &mut Vec<u16>, i: usize, depth: usize) -> Option<usize> {
        self.rule(b"GSUB", rule, 7)?.into_iter().find_map(|(kind, s)| match kind {
            1 => self.replace(s, seq, i),
            4 => self.ligature(s, seq, i),
            6 if depth < 4 => {
                let (input, rules) = self.context(s, seq, i)?;
                let len = seq.len();
                for (place, rule) in rules {
                    if i + place < seq.len() {
                        self.apply(rule, seq, i + place, depth + 1);
                    }
                }
                Some((input + seq.len()).saturating_sub(len))
            }
            _ => None,
        })
    }

    /// Apply a rule for placing where it fits at `i`. How many glyphs it was for.
    fn shift(&self, rule: usize, seq: &[u16], at: &mut [(f32, f32)], i: usize, depth: usize) -> Option<usize> {
        let d = &self.data[..];
        self.rule(b"GPOS", rule, 9)?.into_iter().find_map(|(kind, s)| match kind {
            1 => {
                let c = coverage(d, s + u16_at(d, s + 2), seq[i])?;
                let has = u16_at(d, s + 4);
                let v = if u16_at(d, s) == 1 { s + 6 } else { s + 8 + c * 2 * has.count_ones() as usize };
                // Values stand one after another, without those that are not used.
                let value = |bit: usize| if has & bit != 0 { i16_at(d, v + 2 * (has & (bit - 1)).count_ones() as usize) } else { 0.0 };
                at[i].0 += value(1);
                at[i].1 += value(4);
                Some(1)
            }
            // Hung on a point of the glyph before it.
            4 | 6 if i > 0 => {
                let c = coverage(d, s + u16_at(d, s + 2), seq[i])?;
                let on = coverage(d, s + u16_at(d, s + 4), seq[i - 1])?;
                let (marks, bases) = (s + u16_at(d, s + 8), s + u16_at(d, s + 10));
                let (class, mark) = (u16_at(d, marks + 2 + c * 4), marks + u16_at(d, marks + 4 + c * 4));
                let base = bases + u16_at(d, bases + 2 + (on * u16_at(d, s + 6) + class) * 2);
                at[i].0 = at[i - 1].0 - at[i - 1].1 + i16_at(d, base + 2) - i16_at(d, mark + 2);
                Some(1)
            }
            8 if depth < 4 => {
                let (input, rules) = self.context(s, seq, i)?;
                for (place, rule) in rules {
                    if i + place < seq.len() {
                        self.shift(rule, seq, at, i + place, depth + 1);
                    }
                }
                Some(input)
            }
            _ => None,
        })
    }

    fn replace(&self, s: usize, seq: &mut [u16], i: usize) -> Option<usize> {
        let d = &self.data[..];
        let c = coverage(d, s + u16_at(d, s + 2), seq[i])?;
        seq[i] = if u16_at(d, s) == 1 { seq[i].wrapping_add(u16_at(d, s + 4) as u16) } else { u16_at(d, s + 6 + c * 2) as u16 };
        Some(1)
    }

    fn ligature(&self, s: usize, seq: &mut Vec<u16>, i: usize) -> Option<usize> {
        let d = &self.data[..];
        let c = coverage(d, s + u16_at(d, s + 2), seq[i])?;
        let set = s + u16_at(d, s + 6 + c * 2);
        for k in 0..u16_at(d, set) {
            let l = set + u16_at(d, set + 2 + k * 2);
            let n = u16_at(d, l + 2);
            if n > 0 && i + n <= seq.len() && (1..n).all(|k| u16_at(d, l + 4 + (k - 1) * 2) == seq[i + k] as usize) {
                seq.splice(i..i + n, [u16_at(d, l) as u16]);
                return Some(1);
            }
        }
        None
    }

    /// A rule that looks at the glyphs before and after: how many it is about if
    /// they are right, and the rules to use, each with its place among those.
    fn context(&self, s: usize, seq: &[u16], i: usize) -> Option<(usize, Vec<(usize, usize)>)> {
        let d = &self.data[..];
        if u16_at(d, s) != 3 {
            return None;
        }
        let mut at = s + 2;
        let mut part = || {
            let n = u16_at(d, at);
            let v: Vec<usize> = (0..n).map(|k| s + u16_at(d, at + 2 + k * 2)).collect();
            at += 2 + n * 2;
            v
        };
        let (before, input, after) = (part(), part(), part());
        let fits = |t: usize, g: Option<&u16>| g.is_some_and(|g| coverage(d, t, *g).is_some());
        let right = before.iter().enumerate().all(|(k, t)| i > k && fits(*t, seq.get(i - 1 - k)))
            && input.iter().enumerate().all(|(k, t)| fits(*t, seq.get(i + k)))
            && after.iter().enumerate().all(|(k, t)| fits(*t, seq.get(i + input.len() + k)));
        right.then(|| (input.len(), (0..u16_at(d, at)).map(|k| (u16_at(d, at + 2 + k * 4), u16_at(d, at + 4 + k * 4))).collect()))
    }
}
