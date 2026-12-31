//! What is looked at closely is read on a thread of its own, which has it open
//! for as long as it is looked at. Only what was asked for last is made.

use super::{Kind, leaves};
use crate::launcher::App;
use crate::load;
use crate::work::{Done, Work};
use engine::{files, mime};
use paint::moving::Moving;
use paint::{Ask, Picture, Shrink};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use sys::guard;

/// A picture of it: how large, and of which part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub page: usize,
    pub w: usize,
    pub h: usize,
    pub part: Option<[f32; 4]>,
}

impl Shot {
    pub fn ask(&self) -> Ask {
        Ask { w: self.w, h: self.h, part: self.part }
    }
}

/// What there is to know of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    /// In pixels. Drawings have none, and can be any size.
    pub size: Option<(f32, f32)>,
    pub pages: usize,
    /// It moves, for so many seconds. A picture that moves starts again.
    pub film: bool,
    pub length: f64,
}

pub enum News {
    About(About),
    /// The picture, and how long it took.
    Made(Picture, Shot, Duration),
    /// There is a new picture of a film, to be fetched.
    Frame,
    /// It was seen to its end.
    Ended,
    Cannot,
}

#[derive(Default)]
pub struct Wish {
    whole: Option<Shot>,
    part: Option<Shot>,
    play: bool,
    seek: Option<f64>,
    pub over: bool,
}

pub struct Line {
    wish: Mutex<Wish>,
    bell: Condvar,
    /// Counts what makes the work under way useless.
    pub turn: AtomicU32,
    /// The newest picture of a film, until it is fetched.
    frame: Mutex<Option<(Picture, Shot, f64)>>,
}

impl Line {
    pub fn lock(&self) -> MutexGuard<'_, Wish> {
        self.wish.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// It was not finished. The whole is still wanted, whatever part of it is.
    pub fn again(&self, s: Shot) {
        if s.part.is_none() {
            self.lock().whole.get_or_insert(s);
        }
    }
}

/// A file that is being shown. The thread ends when this goes.
pub struct Show {
    line: Arc<Line>,
    pub id: u32,
}

impl Drop for Show {
    fn drop(&mut self) {
        self.line.lock().over = true;
        self.line.turn.fetch_add(1, Relaxed);
        self.line.bell.notify_all();
    }
}

impl Show {
    pub fn new(work: &Work, path: &str, kind: Kind) -> Show {
        static IDS: AtomicU32 = AtomicU32::new(1);
        let id = IDS.fetch_add(1, Relaxed);
        let line = Arc::new(Line { wish: Mutex::default(), bell: Condvar::new(), turn: AtomicU32::new(0), frame: Mutex::new(None) });
        let (path, l, (out, wake)) = (path.to_string(), line.clone(), work.sender());
        let tell = move |n: News| {
            let _ = out.send(Box::new(move |a: &mut App| a.viewer_news(id, n)) as Done);
            wake();
        };
        let job = load::billed(move || {
            if guard::guarded(|| run(&l, &path, kind, &tell)).is_none() {
                tell(News::Cannot);
            }
            // All it had open is closed by now.
            sys::trim_memory();
        });
        let _ = std::thread::Builder::new().name("show".into()).stack_size(if kind == Kind::Pages { guard::STACK } else { 1 << 20 }).spawn(job);
        Show { line, id }
    }

    fn wish(&self, f: impl FnOnce(&mut Wish)) {
        f(&mut self.line.lock());
        self.line.bell.notify_all();
    }

    pub fn whole(&self, s: Shot) {
        self.wish(|w| w.whole = Some(s));
    }

    /// `cut`: what is being made now is not worth waiting for.
    pub fn part(&self, s: Option<Shot>, cut: bool) {
        if cut {
            self.line.turn.fetch_add(1, Relaxed);
        }
        self.wish(|w| w.part = s);
    }

    pub fn play(&self, on: bool) {
        self.wish(|w| w.play = on);
    }

    pub fn seek(&self, to: f64) {
        self.wish(|w| w.seek = Some(to));
    }

    pub fn frame(&self) -> Option<(Picture, Shot, f64)> {
        self.line.frame.lock().ok()?.take()
    }
}

/// A file that ends early when it is no longer wanted.
struct Brake<'a> {
    file: File,
    line: &'a Line,
    turn: u32,
}

impl Read for Brake<'_> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if self.line.turn.load(Relaxed) != self.turn {
            return Err(io::Error::other("no longer wanted"));
        }
        self.file.read(b)
    }
}

impl Seek for Brake<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.file.seek(to)
    }
}

/// Wait for the next picture that is wanted, unless it is over.
pub fn next(line: &Line) -> Option<(Shot, u32)> {
    let mut w = line.lock();
    loop {
        if w.over {
            return None;
        }
        if let Some(s) = w.whole.take().or_else(|| w.part.take()) {
            return Some((s, line.turn.load(Relaxed)));
        }
        w = line.bell.wait(w).unwrap_or_else(|e| e.into_inner());
    }
}

fn run(line: &Line, path: &str, kind: Kind, tell: &dyn Fn(News)) {
    if kind == Kind::Pages {
        if leaves::run(line, path, tell) {
            return;
        }
    } else if let Some(mut f) = film(path, kind) {
        tell(News::About(About { size: Some(f.size()), pages: 1, film: true, length: f.length() }));
        return play(line, &mut *f, tell);
    }
    let own = |p: &PathBuf| File::open(p).ok().and_then(Picture::measure);
    let mut file = PathBuf::from(path);
    let mut size = own(&file);
    // What we cannot read ourselves, the system may.
    if size.is_none() && !mime::is_a(mime::of(path), "image/svg+xml") {
        let Some(t) = files::thumbnail(path, 1024) else { return tell(News::Cannot) };
        file = t;
        size = own(&file);
    }
    tell(News::About(About { size: size.map(|(w, h)| (w as f32, h as f32)), pages: 1, ..About::default() }));
    while let Some((shot, turn)) = next(line) {
        let start = Instant::now();
        let p = File::open(&file).ok().and_then(|file| Picture::read(Brake { file, line, turn }, &shot.ask()));
        match p {
            Some(p) => tell(News::Made(p, shot, start.elapsed())),
            None if line.turn.load(Relaxed) != turn => line.again(shot),
            None => tell(News::Cannot),
        }
    }
}

// ---- what moves ------------------------------------------------------------

trait Film {
    fn size(&self) -> (f32, f32);
    fn length(&self) -> f64;
    /// Go on by one picture, and say how long that is to be seen. When it is
    /// late, some may be left out.
    fn step(&mut self, late: bool) -> Option<Duration>;
    /// The one it is at.
    fn picture(&self, s: &Shot) -> Picture;
    /// When that is, in seconds.
    fn at(&self) -> f64;
    fn seek(&mut self, to: f64);
    /// Whether it begins again at its end.
    fn loops(&self) -> bool;
}

fn film(path: &str, kind: Kind) -> Option<Box<dyn Film>> {
    if kind == Kind::Film {
        return Some(Box::new(Reel::new(path)?));
    }
    let m = Moving::new(File::open(path).ok()?)?;
    let mut f = Strip { m, at: 0.0, next: 0.0 };
    // Most of them have a single picture.
    f.step(false)?;
    f.step(false)?;
    f.seek(0.0);
    Some(Box::new(f))
}

/// A GIF or a WebP.
struct Strip {
    m: Moving<'static>,
    at: f64,
    next: f64,
}

impl Film for Strip {
    fn size(&self) -> (f32, f32) {
        (self.m.now.w as f32, self.m.now.h as f32)
    }

    fn length(&self) -> f64 {
        0.0
    }

    fn step(&mut self, _: bool) -> Option<Duration> {
        // Those that say nothing sensible are shown at the usual pace.
        let ms = self.m.next().map(|n| if n < 20 { 100 } else { n })? as u64;
        self.at = self.next;
        self.next += ms as f64 / 1000.0;
        Some(Duration::from_millis(ms))
    }

    fn picture(&self, s: &Shot) -> Picture {
        let from = &self.m.now;
        let (w, h) = (from.w, from.h);
        let mut out = Shrink::new(w, h, &s.ask());
        from.px.chunks_exact(w).enumerate().for_each(|(j, r)| out.row(j, r));
        out.finish()
    }

    fn at(&self) -> f64 {
        self.at
    }

    fn seek(&mut self, _: f64) {
        self.m.begin();
        (self.at, self.next) = (0.0, 0.0);
    }

    fn loops(&self) -> bool {
        true
    }
}

/// A film, without its sound.
struct Reel {
    m: film::Movie,
    now: (Rc<film::Pic>, f64),
    next: Option<(Rc<film::Pic>, f64)>,
    lasts: f64,
}

impl Reel {
    fn new(path: &str) -> Option<Reel> {
        let mut m = film::Movie::open(path)?;
        let now = m.next(false)?;
        m.size()?;
        Some(Reel { m, next: Some(now.clone()), now, lasts: 0.04 })
    }
}

impl Film for Reel {
    fn size(&self) -> (f32, f32) {
        self.m.size().unwrap_or((1.0, 1.0))
    }

    fn length(&self) -> f64 {
        self.m.length()
    }

    fn step(&mut self, late: bool) -> Option<Duration> {
        self.now = self.next.take()?;
        self.next = self.m.next(late);
        if let Some(n) = &self.next {
            self.lasts = (n.1 - self.now.1).clamp(0.0, 10.0);
        }
        Some(Duration::from_secs_f64(self.lasts))
    }

    fn picture(&self, s: &Shot) -> Picture {
        self.m.draw(&self.now.0, &s.ask()).unwrap_or_else(|| Picture::new(1, 1))
    }

    fn at(&self) -> f64 {
        self.now.1.max(0.0)
    }

    fn seek(&mut self, to: f64) {
        self.m.seek(to, Duration::from_millis(300));
        self.next = self.m.next(false);
    }

    fn loops(&self) -> bool {
        false
    }
}

fn play(line: &Line, f: &mut dyn Film, tell: &dyn Fn(News)) {
    let send = |p: Picture, s: Shot, at: f64| {
        let old = line.frame.lock().ok().and_then(|mut l| l.replace((p, s, at)));
        // One that was not fetched yet makes room for this.
        if old.is_none() {
            tell(News::Frame);
        }
    };
    let mut lasts = f.step(false).unwrap_or_default();
    let mut due = Instant::now();
    let (mut shown, mut shot): (Option<Shot>, Option<Shot>) = (None, None);
    let mut ended = false;
    loop {
        let seek = {
            let mut w = line.lock();
            loop {
                if w.over {
                    return;
                }
                shot = w.part.or(w.whole).or(shot);
                if ended && w.play && w.seek.is_none() {
                    w.seek = Some(0.0);
                }
                if shot.is_some() && (shot != shown || w.seek.is_some() || (w.play && !ended)) {
                    break;
                }
                // It goes on from here when it is wanted again.
                w = line.bell.wait(w).unwrap_or_else(|e| e.into_inner());
                due = Instant::now();
            }
            if !w.play {
                due = Instant::now();
            }
            w.seek.take()
        };
        let Some(s) = shot else { continue };
        if let Some(to) = seek {
            f.seek(to);
            lasts = f.step(false).unwrap_or_default();
            (ended, due, shown) = (false, Instant::now(), None);
        }
        if shown != shot {
            send(f.picture(&s), s, f.at());
            shown = shot;
            continue;
        }
        due += lasts;
        // One that is too slow for its pace is not hurried through.
        if due + Duration::from_millis(250) < Instant::now() {
            due = Instant::now();
        }
        match f.step(due < Instant::now()) {
            Some(l) => lasts = l,
            None if f.loops() => {
                f.seek(0.0);
                lasts = f.step(false).unwrap_or(Duration::from_millis(100));
            }
            None => {
                ended = true;
                line.lock().play = false;
                tell(News::Ended);
                continue;
            }
        }
        let p = f.picture(&s);
        let mut w = line.lock();
        while !w.over && w.play && w.seek.is_none() {
            let rest = due.saturating_duration_since(Instant::now());
            if rest.is_zero() {
                break;
            }
            w = line.bell.wait_timeout(w, rest).unwrap_or_else(|e| e.into_inner()).0;
        }
        if w.over {
            return;
        }
        drop(w);
        send(p, s, f.at());
    }
}
