//! Painting only what changed. A frame is first gone through without touching
//! a pixel, to note what would be drawn and where. Beside the notes of the
//! frame that the pixels still hold, that tells which parts have to be
//! painted anew; the rest stays as it is.

use crate::canvas::{Canvas, Clip};
use crate::glass::Small;
use crate::look::Look;

/// A number that stands for everything a drawing is made with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sum(u64);

impl Sum {
    pub fn new(kind: u64) -> Sum {
        Sum(0x243f_6a88_85a3_08d3).and(kind)
    }

    #[inline(always)]
    pub fn and(self, v: u64) -> Sum {
        let h = (self.0 ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        Sum(h ^ h >> 29)
    }

    pub fn floats(self, v: &[f32]) -> Sum {
        v.iter().fold(self, |s, v| s.and(v.to_bits() as u64))
    }

    pub fn clip(self, c: &Clip) -> Sum {
        self.and(c.x0 as u32 as u64 | (c.y0 as u32 as u64) << 32).and(c.x1 as u32 as u64 | (c.y1 as u32 as u64) << 32)
    }

    pub fn bytes(self, v: &[u8]) -> Sum {
        let (whole, rest) = v.as_chunks::<8>();
        let s = whole.iter().fold(self, |s, b| s.and(u64::from_le_bytes(*b)));
        rest.iter().fold(s.and(rest.len() as u64), |s, b| s.and(*b as u64))
    }

    pub fn pixels(self, v: &[u32]) -> Sum {
        let (whole, rest) = v.as_chunks::<2>();
        let s = whole.iter().fold(self, |s, p| s.and(p[0] as u64 | (p[1] as u64) << 32));
        rest.iter().fold(s, |s, p| s.and(*p as u64))
    }
}

impl Clip {
    pub const NONE: Clip = Clip { x0: 0, y0: 0, x1: 0, y1: 0 };

    pub fn cut(&self, o: &Clip) -> Clip {
        Clip { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) }
    }

    pub fn empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    fn meets(&self, o: &Clip) -> bool {
        !self.cut(o).empty()
    }

    fn holds(&self, o: &Clip) -> bool {
        self.cut(o) == *o
    }

    fn with(&self, o: &Clip) -> Clip {
        Clip { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }

    fn pixels(&self) -> i64 {
        (self.x1 - self.x0) as i64 * (self.y1 - self.y0) as i64
    }
}

/// One thing that was drawn, and the only pixels it can have changed.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Mark {
    area: Clip,
    sum: Sum,
}

/// A pane of glass, which shows what is beneath and around it.
struct Pane {
    area: Clip,
    /// All that it looks at.
    sees: Clip,
    /// Stands for the pane and everything it sees.
    sum: Sum,
}

/// What is under a pane, blurred, for as long as nothing there changes.
struct Blurred {
    sum: Sum,
    small: Small,
}

/// The notes of one frame while it is drawn.
#[derive(Default)]
pub struct Log {
    marks: Vec<Mark>,
    panes: Vec<Pane>,
    blurred: Vec<Blurred>,
}

impl Log {
    pub fn mark(&mut self, area: Clip, sum: Sum) {
        self.marks.push(Mark { area, sum: sum.clip(&area) });
    }

    /// Note a pane, and get the number for it and what it stands on.
    pub fn pane(&mut self, area: Clip, sees: Clip, sum: Sum) -> Sum {
        let sum = self.marks.iter().filter(|m| m.area.meets(&sees)).fold(sum.clip(&sees), |s, m| s.and(m.sum.0));
        self.panes.push(Pane { area, sees, sum });
        self.mark(area, sum);
        sum
    }

    pub(crate) fn blurred(&mut self, sum: Sum) -> Option<Small> {
        let i = self.blurred.iter().position(|b| b.sum == sum)?;
        Some(self.blurred.swap_remove(i).small)
    }

    pub(crate) fn keep(&mut self, sum: Sum, small: Small) {
        self.blurred.push(Blurred { sum, small });
    }
}

/// What one set of pixels holds.
#[derive(Default)]
struct Shown {
    marks: Vec<Mark>,
    /// How large and in which look; `None` while nothing is known.
    how: Option<(usize, usize, f32, Look)>,
}

/// What is remembered from frame to frame about the pictures that a window
/// switches between.
#[derive(Default)]
pub struct Memory {
    shown: [Shown; 2],
    /// Which of them was painted last.
    last: usize,
    blurred: Vec<Blurred>,
    /// How often a frame came out differently the second time.
    pub fickle: usize,
}

/// The pixels to paint on: which of the window's pictures they are, and
/// whether they still hold what was last painted there.
pub struct Sheet<'a> {
    pub px: &'a mut [u32],
    pub w: usize,
    pub h: usize,
    pub scale: f32,
    pub which: usize,
    pub kept: bool,
}

impl Memory {
    /// Paint a frame. `draw` has to draw all of it, and may be asked to more
    /// than once. Returns where it differs from the frame painted before.
    pub fn paint(&mut self, s: Sheet, draw: &mut dyn FnMut(&mut Canvas)) -> Vec<Clip> {
        let Sheet { px, w, h, scale, which, kept } = s;
        let all = Clip { x0: 0, y0: 0, x1: w as i32, y1: h as i32 };
        let how = Some((w, h, scale, crate::look::now()));
        let mut log = Log { blurred: std::mem::take(&mut self.blurred), ..Log::default() };
        let mut go = |log: Log, parts: Vec<Clip>| {
            let mut c = Canvas::new(&mut *px, w, h, scale);
            (c.parts, c.log) = (parts, Some(log));
            draw(&mut c);
            c.log.take().unwrap()
        };
        let again = |log: Log| Log { blurred: log.blurred, ..Log::default() };

        let mut full = !kept || self.shown[which].how != how;
        if !full {
            log = go(log, Vec::new());
            let mut parts = differing(&self.shown[which].marks, &log.marks, &all);
            log.see_through(&mut parts);
            if !parts.is_empty() {
                let first = std::mem::take(&mut log.marks);
                log = go(again(log), parts);
                // Something was not the same any more, such as the time.
                full = first != log.marks;
                self.fickle += full as usize;
            }
        }
        let mut sure = true;
        if full {
            let before = std::mem::take(&mut log.marks);
            log = go(again(log), vec![all]);
            sure = before.is_empty() || before == log.marks;
        }
        let last = &self.shown[self.last];
        let changed = if last.how == how { differing(&last.marks, &log.marks, &all) } else { vec![all] };
        self.shown[which] = Shown { marks: log.marks, how: how.filter(|_| sure) };
        self.last = which;
        self.blurred = log.blurred;
        self.blurred.retain(|b| log.panes.iter().any(|p| p.sum == b.sum));
        changed
    }

    /// Know nothing any more, and need no memory for it.
    pub fn forget(&mut self) {
        *self = Memory::default();
    }
}

impl Log {
    /// Where a pane is painted anew and its blur isn't known, everything it
    /// looks at has to be painted first.
    fn see_through(&self, parts: &mut Vec<Clip>) {
        loop {
            let unseen = |p: &&Pane| {
                parts.iter().any(|r| r.meets(&p.area)) && !parts.iter().any(|r| r.holds(&p.sees)) && !self.blurred.iter().any(|b| b.sum == p.sum)
            };
            let Some(p) = self.panes.iter().find(unseen) else { return };
            add(parts, p.sees, 0);
        }
    }
}

/// The parts in which two frames differ, apart from each other.
fn differing(old: &[Mark], new: &[Mark], all: &Clip) -> Vec<Clip> {
    let same = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let (old, new) = (&old[same..], &new[same..]);
    let same = old.iter().rev().zip(new.iter().rev()).take_while(|(a, b)| a == b).count();
    let (old, new) = (&old[..old.len() - same], &new[..new.len() - same]);

    // Whatever is in both and in the same order leaves the same pixels.
    let mut places: Vec<(u64, usize)> = old.iter().enumerate().map(|(i, m)| (m.sum.0, i)).collect();
    places.sort_unstable();
    let mut taken = vec![false; old.len()];
    let pairs: Vec<(usize, usize)> = new
        .iter()
        .enumerate()
        .filter_map(|(n, m)| {
            let from = places.partition_point(|p| p.0 < m.sum.0);
            let i = places[from..].iter().take_while(|p| p.0 == m.sum.0).map(|p| p.1).find(|&i| !taken[i])?;
            taken[i] = true;
            Some((n, i))
        })
        .collect();
    let (mut old_stays, mut new_stays) = (vec![false; old.len()], vec![false; new.len()]);
    for i in rising(&pairs) {
        new_stays[pairs[i].0] = true;
        old_stays[pairs[i].1] = true;
    }
    let gone = old.iter().zip(&old_stays).filter(|m| !m.1);
    let come = new.iter().zip(&new_stays).filter(|m| !m.1);
    let mut parts = Vec::new();
    for (m, _) in gone.chain(come) {
        add(&mut parts, m.area.cut(all), 4096);
    }
    // Many small ones cost more than they save.
    let mut slack = 16_384;
    while parts.len() > 12 {
        for p in std::mem::take(&mut parts) {
            add(&mut parts, p, slack);
        }
        slack *= 4;
    }
    parts
}

/// The longest choice of pairs in which the second numbers rise too.
fn rising(pairs: &[(usize, usize)]) -> Vec<usize> {
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![usize::MAX; pairs.len()];
    for (i, p) in pairs.iter().enumerate() {
        let at = ends.partition_point(|&e| pairs[e].1 < p.1);
        if at > 0 {
            before[i] = ends[at - 1];
        }
        if at == ends.len() { ends.push(i) } else { ends[at] = i }
    }
    let mut out = Vec::new();
    let mut at = ends.last().copied().unwrap_or(usize::MAX);
    while at != usize::MAX {
        out.push(at);
        at = before[at];
    }
    out
}

/// Add a part, joined with those it touches and with those near enough that
/// at most `slack` pixels are painted for nothing.
fn add(parts: &mut Vec<Clip>, mut p: Clip, slack: i64) {
    if p.empty() {
        return;
    }
    while let Some(i) = parts.iter().position(|o| o.meets(&p) || o.with(&p).pixels() - o.pixels() - p.pixels() <= slack) {
        p = p.with(&parts.swap_remove(i));
    }
    parts.push(p);
}
