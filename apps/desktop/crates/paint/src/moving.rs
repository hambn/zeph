//! Pictures that move: GIF and WebP. One step after another is put on what
//! the ones before left.

use crate::picture::Picture;
use crate::shrink::{Ask, Shrink};
use crate::source::Source;
use crate::{gif, webp};
use std::io::{Read, Seek};

/// What one step changes.
pub struct Step {
    pub x: usize,
    pub y: usize,
    /// Its size in the file, whatever size the picture was made in.
    pub w: usize,
    pub h: usize,
    pub picture: Picture,
    pub millis: u32,
    /// What was there shows through, instead of being taken away.
    pub over: bool,
    /// Its place is emptied before the next one.
    pub clear: bool,
    /// Its place is as it was before, before the next one.
    pub back: bool,
}

impl Step {
    /// Whether the picture is as large as was said.
    fn right(&self) -> bool {
        (self.picture.w, self.picture.h) == (self.w, self.h)
    }
}

pub(crate) trait Moves {
    fn size(&self) -> (usize, usize);
    fn begin(&mut self);
    /// The next step. `ask` says for its size how it is wanted.
    fn next(&mut self, s: &mut Source, ask: &mut dyn FnMut(usize, usize) -> Ask) -> Option<Step>;
}

/// The first step by itself, without the memory a film takes.
pub(crate) fn first(f: &mut dyn Moves, s: &mut Source, ask: &Ask) -> Option<Picture> {
    let (w, h) = f.size();
    if !ask.sane(w, h) {
        return None;
    }
    let mut whole = false;
    let step = f.next(s, &mut |a, b| {
        whole = (a, b) == (w, h);
        if whole { *ask } else { Ask::ALL }
    })?;
    if whole {
        return Some(step.picture);
    }
    if !step.right() {
        return None;
    }
    let mut out = Shrink::new(w, h, ask);
    let (_, _, y0, y1) = ask.reach(w, h);
    let mut px = vec![0; w];
    for y in y0..y1 {
        px.fill(0);
        if (step.y..step.y + step.h).contains(&y) && step.x < w {
            let row = &step.picture.px[(y - step.y) * step.w..][..step.w.min(w - step.x)];
            px[step.x..step.x + row.len()].copy_from_slice(row);
        }
        out.row(y, &px);
    }
    Some(out.finish())
}

/// Plays one of them.
pub struct Moving<'a> {
    s: Source<'a>,
    film: Box<dyn Moves>,
    /// What can be seen now, in the size of the file.
    pub now: Picture,
    left: Option<Left>,
    /// Which step this is, counted from the start.
    pub at: usize,
}

/// What is to be done before the next step.
struct Left {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    /// What was there. Empty when it is to be cleared.
    was: Vec<u32>,
}

/// Larger ones stand still.
const MOST: usize = 4_000_000;

impl<'a> Moving<'a> {
    pub fn new(from: impl Read + Seek + 'a) -> Option<Moving<'a>> {
        let mut s = Source::new(from);
        let head = s.ahead(32);
        let film: Box<dyn Moves> = if gif::is(head) {
            Box::new(gif::Film::new(&mut s)?)
        } else if webp::is(head) {
            Box::new(webp::Film::new(&mut s)?)
        } else {
            return None;
        };
        let (w, h) = film.size();
        (w > 0 && h > 0 && w * h <= MOST).then(|| Moving { s, film, now: Picture::new(w, h), left: None, at: 0 })
    }

    /// Start again.
    pub fn begin(&mut self) {
        self.film.begin();
        self.now.px.fill(0);
        (self.left, self.at) = (None, 0);
    }

    /// Go on by one step, and say for how many milliseconds it is to be seen.
    /// `None` at the end.
    pub fn next(&mut self) -> Option<u32> {
        let most = self.now.w * self.now.h;
        let mut fits = true;
        let step = self.film.next(&mut self.s, &mut |w, h| {
            fits = w * h <= most;
            if fits { Ask::ALL } else { Ask::fit(1, 1) }
        })?;
        if !fits || !step.right() {
            return None;
        }
        self.at += 1;
        let w = self.now.w;
        if let Some(l) = self.left.take() {
            for r in 0..l.h {
                let row = &mut self.now.px[(l.y + r) * w + l.x..][..l.w];
                match l.was.get(r * l.w..(r + 1) * l.w) {
                    Some(was) => row.copy_from_slice(was),
                    None => row.fill(0),
                }
            }
        }
        let (x, y) = (step.x.min(w), step.y.min(self.now.h));
        let (cw, ch) = (step.w.min(w - x), step.h.min(self.now.h - y));
        if step.clear || step.back {
            let was = match step.back {
                true => (0..ch).flat_map(|r| self.now.px[(y + r) * w + x..][..cw].iter().copied()).collect(),
                false => Vec::new(),
            };
            self.left = Some(Left { x, y, w: cw, h: ch, was });
        }
        for r in 0..ch {
            let from = &step.picture.px[r * step.w..][..cw];
            let to = &mut self.now.px[(y + r) * w + x..][..cw];
            if !step.over {
                to.copy_from_slice(from);
                continue;
            }
            for (o, p) in to.iter_mut().zip(from) {
                *o = match p >> 24 {
                    0 => *o,
                    255 => *p,
                    _ => crate::canvas::over(*o, *p),
                };
            }
        }
        Some(step.millis)
    }
}
