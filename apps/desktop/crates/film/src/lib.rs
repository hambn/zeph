//! Films: the files they come in, and their pictures. No sound.

mod avc;
mod draw;
mod mkv;
mod mp4;

use std::fs::File;
use std::rc::Rc;
use std::time::{Duration, Instant};

use paint::{Ask, Picture};

pub use avc::Pic;
use avc::Avc;

/// No single picture is longer in a file, in bytes.
const MOST: usize = 32 << 20;

/// How many pictures have to be of a kind we know before a film is played.
const LOOKED_AT: usize = 48;

/// What a file says of its pictures.
struct Info {
    config: Vec<u8>,
    /// In seconds, or 0 when it doesn't say.
    length: f64,
    /// How many quarters it has to be turned to the right.
    turn: u32,
    aspect: Option<(u32, u32)>,
}

/// The pictures in a file, as they are written.
trait Track {
    fn info(&self) -> &Info;
    /// Puts the next one into `out` and says when it is seen.
    fn next(&mut self, out: &mut Vec<u8>) -> Option<f64>;
    /// Goes to a picture at or before `to` that needs none before it.
    fn seek(&mut self, to: f64);
}

pub struct Movie {
    track: Box<dyn Track>,
    avc: Avc,
    data: Vec<u8>,
    ended: bool,
    /// Pictures before this are only read because later ones need them, for no longer than that.
    from: f64,
    until: Option<Instant>,
    /// The last of those.
    before: Option<(Rc<Pic>, f64)>,
}

impl Movie {
    /// Nothing when it is a kind of film that isn't read here.
    pub fn open(path: &str) -> Option<Movie> {
        let open = || File::open(path).ok();
        let mut track: Box<dyn Track> = match mp4::Mp4::new(open()?) {
            Some(m) => Box::new(m),
            None => Box::new(mkv::Mkv::new(open()?)?),
        };
        let mut avc = Avc::new(&track.info().config)?;
        let mut data = Vec::new();
        for i in 0..LOOKED_AT {
            match track.next(&mut data) {
                Some(_) if avc.knows(&data) => {}
                None if i > 0 => break,
                _ => return None,
            }
        }
        track.seek(0.0);
        Some(Movie { track, avc, data, ended: false, from: 0.0, until: None, before: None })
    }

    /// The next picture and when it is seen. With `hurry`, those that no other needs are left out.
    pub fn next(&mut self, hurry: bool) -> Option<(Rc<Pic>, f64)> {
        loop {
            if let Some(p) = self.avc.next() {
                if p.1 >= self.from - 1e-6 || self.until.is_some_and(|u| u < Instant::now()) {
                    (self.from, self.until, self.before) = (f64::MIN, None, None);
                    return Some(p);
                }
                self.before = Some(p);
                continue;
            }
            if self.ended {
                return self.before.take();
            }
            match self.track.next(&mut self.data) {
                Some(pts) => self.avc.feed(&self.data, pts, hurry || pts < self.from - 1e-6),
                None => {
                    self.ended = true;
                    self.avc.end();
                }
            }
        }
    }

    /// The next picture is the one at `to`, or one before it if finding that takes too long.
    pub fn seek(&mut self, to: f64, patience: Duration) {
        self.avc.clear();
        self.track.seek(to);
        (self.ended, self.from, self.before) = (false, to, None);
        self.until = Instant::now().checked_add(patience);
    }

    pub fn length(&self) -> f64 {
        self.track.info().length
    }

    /// In pixels, as it is seen.
    pub fn size(&self) -> Option<(f32, f32)> {
        let i = self.track.info();
        let (w, h) = draw::size(&self.avc.look()?, i.aspect);
        Some(if i.turn % 2 == 1 { (h, w) } else { (w, h) })
    }

    pub fn draw(&self, p: &Pic, ask: &Ask) -> Option<Picture> {
        let i = self.track.info();
        let l = self.avc.look().filter(|l| l.size == (p.w * 16, p.h * 16))?;
        Some(draw::draw(p, &l, i.aspect, i.turn, ask))
    }
}

/// A picture to know a film by, from a little after its start.
pub fn poster(path: &str, w: usize, h: usize) -> Option<Picture> {
    let mut m = Movie::open(path)?;
    m.seek((m.length() * 0.1).min(20.0), Duration::ZERO);
    let (p, _) = m.next(false)?;
    m.draw(&p, &Ask::fit(w, h))
}
