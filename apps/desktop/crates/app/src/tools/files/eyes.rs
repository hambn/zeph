//! Reading the text in pictures, films and scanned documents, so that a search
//! can find it. The thread that keeps the lists does it when nothing else is
//! left to do. The networks are in memory only as long as there is something
//! to read with them.

use crate::item::Mode;
use crate::launcher::viewer::bytes;
use crate::load;
use crate::models::{self, ON};
use crate::prefs;
use engine::files::{self, Sight, pdf};
use engine::md5;
use engine::models::{OCR, chosen};
use engine::settings::Settings;
use ocr::{Eyes, Gray, Reader};
use paint::{Ask, Picture};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sys::guard::guarded;

/// Another one has everything read again: for when it is read better than before.
const HOW: u32 = 1;

/// No longer than this is spent on one picture.
const LATE: Duration = Duration::from_secs(20);
/// It rests after each picture as long as that took, but no longer than this.
const REST: Duration = Duration::from_secs(5);
/// How long it is believed that the computer is plugged in.
const PLUGGED: Duration = Duration::from_secs(5);

/// How long the longer side of a picture may be when it is read. Photos have
/// more points than they show things.
const PHOTO: usize = 2400;
/// Other pictures may be as large as this, in points.
const LARGE: usize = 6_000_000;
const FRAME: usize = 1280;
/// Points of a page to an inch.
const PAGE: f32 = 170.0;

/// So many pictures of a film are looked at, no closer than this in seconds.
const FRAMES: f64 = 60.0;
const APART: f64 = 3.0;
/// A page with fewer letters is a picture of one.
const WRITTEN: usize = 100;
/// No more text is wanted from one file.
const ENOUGH: usize = 60_000;
/// So many pictures of one document.
const HELD: usize = 40;

// ---- which networks ------------------------------------------------------------

/// The networks to read with, and a number that is another one for others.
#[derive(Clone, Default, PartialEq)]
struct With {
    folders: Vec<PathBuf>,
    version: u64,
}

static WITH: Mutex<With> = Mutex::new(With { folders: Vec::new(), version: 0 });

fn with() -> With {
    WITH.lock().unwrap().clone()
}

/// Follow the settings. Says whether pictures are to be read now that were not
/// before, or with others.
pub fn follow(set: &Settings) -> bool {
    let on = prefs::on(set, ON);
    let new = files::keep_seen(on);
    let mut w = With::default();
    if on {
        let ids = models::chosen(set);
        w.folders = chosen(OCR, &ids.iter().map(String::as_str).collect::<Vec<_>>());
        let made = |p: &PathBuf| format!("{}{}", p.file_name().unwrap_or_default().display(), std::fs::read_to_string(p.join("made")).unwrap_or_default());
        let all = md5::hex(format!("{HOW}{}", w.folders.iter().map(made).collect::<String>()).as_bytes());
        w.version = u64::from_str_radix(&all[..16], 16).unwrap_or(0) | 2;
    }
    let mut now = WITH.lock().unwrap();
    let other = *now != w;
    *now = w;
    (new || other) && !now.folders.is_empty()
}

fn eyes(folders: &[PathBuf]) -> Result<Eyes, String> {
    let file = |i: usize, name: &str| std::fs::read(folders[i].join(name)).map_err(|e| e.to_string());
    let readers = (0..folders.len()).map(|i| Reader::new(&file(i, "read.onnx")?, &String::from_utf8_lossy(&file(i, "signs.yml")?))).collect::<Result<_, _>>()?;
    // The first is the best one for all.
    Eyes::new(&file(0, "find.onnx")?, readers)
}

// ---- reading -------------------------------------------------------------------

/// Read what is new. `changed` says that the list of files is another one. True
/// when there is more to find.
pub fn read(changed: bool) -> bool {
    let (mut changed, mut new) = (changed, false);
    loop {
        let w = with();
        let checked = Cell::new(None::<(Instant, bool)>);
        let halt = || {
            let (at, on) = checked.get().filter(|c| c.0.elapsed() < PLUGGED).unwrap_or_else(|| (Instant::now(), sys::on_battery()));
            checked.set(Some((at, on)));
            on || with() != w
        };
        if w.folders.is_empty() || halt() {
            return new;
        }
        let mut seer = Seer { folders: w.folders.clone(), eyes: None };
        new |= files::read_seen(changed, w.version, &mut |path, stop| {
            let from = sys::thread_time();
            let t = seer.file(path, stop);
            load::bill(Mode::Files, from);
            t
        }, &halt);
        let used = seer.eyes.is_some();
        drop(seer);
        if used {
            sys::trim_memory();
        }
        if with() == w {
            return new;
        }
        // With the others from now on.
        changed = true;
    }
}

/// Who looks at the files. The networks come with the first one.
struct Seer {
    folders: Vec<PathBuf>,
    eyes: Option<Eyes>,
}

impl Seer {
    /// All text in a file, or none when it was told to stop. What cannot be
    /// read has none.
    fn file(&mut self, path: &str, stop: &dyn Fn() -> bool) -> Option<String> {
        let t = Text { eyes: RefCell::new(self), out: RefCell::default(), stop };
        let _ = guarded(|| match Sight::of(path) {
            Sight::Picture => t.picture(path),
            Sight::Film => t.film(path),
            Sight::Pages => t.pages(path),
            Sight::Inside => t.inside(path),
        });
        if stop() { None } else { Some(t.out.into_inner()) }
    }
}

/// What was read of one file by now.
struct Text<'a> {
    eyes: RefCell<&'a mut Seer>,
    out: RefCell<String>,
    stop: &'a dyn Fn() -> bool,
}

impl Text<'_> {
    fn enough(&self) -> bool {
        (self.stop)() || self.out.borrow().len() >= ENOUGH
    }

    /// Add what a picture says, and rest.
    fn look(&self, p: Picture) {
        let from = Instant::now();
        let g = gray(p);
        let mut seer = self.eyes.borrow_mut();
        if seer.eyes.is_none() {
            seer.eyes = eyes(&seer.folders).ok();
        }
        let Some(eyes) = &seer.eyes else { return };
        let all = eyes.look(&g, &|| (self.stop)() || from.elapsed() > LATE);
        drop(g);
        let mut out = self.out.borrow_mut();
        // A film shows the same for long.
        let had = out.len().saturating_sub(4000);
        let had = (had..=out.len()).find(|i| out.is_char_boundary(*i)).map_or(String::new(), |i| out[i..].to_string());
        for l in all.iter().map(|s| s.text.trim()).filter(|l| !had.lines().any(|h| h == *l)) {
            *out += l;
            out.push('\n');
        }
        drop(out);
        let rest = from.elapsed().min(REST);
        let from = Instant::now();
        while from.elapsed() < rest && !(self.stop)() {
            std::thread::sleep(Duration::from_millis(50).min(rest));
        }
    }

    fn picture(&self, path: &str) {
        let Ok(f) = std::fs::File::open(path) else { return };
        if let Some(p) = open(f) {
            self.look(p);
        }
    }

    fn inside(&self, path: &str) {
        let mut left = HELD;
        files::pictures_in(path, &mut |d| {
            if let Some(p) = open(std::io::Cursor::new(d)) {
                self.look(p);
            }
            left -= 1;
            left > 0 && !self.enough()
        });
    }

    fn pages(&self, path: &str) {
        let Some(b) = bytes(path) else { return };
        let Some(letters) = pdf::letters(&b, self.stop) else { return };
        // Those that were not counted are of a long one with text.
        if letters.iter().all(|n| *n >= WRITTEN) {
            return;
        }
        let Some(d) = pages::Doc::open(&b, self.stop) else { return };
        for i in (0..d.pages()).filter(|i| letters.get(*i).is_some_and(|n| *n < WRITTEN)) {
            if self.enough() {
                return;
            }
            let Some((w, h)) = d.size(i) else { continue };
            let k = (PAGE / 72.0).min(PHOTO as f32 / w.max(h));
            let from = Instant::now();
            if let Some(p) = d.draw(i, &Ask::fit((w * k) as usize, (h * k) as usize), &|| (self.stop)() || from.elapsed() > LATE) {
                self.look(p);
            }
        }
    }

    fn film(&self, path: &str) {
        let Some(mut m) = film::Movie::open(path) else { return };
        let step = (m.length() / FRAMES).max(APART);
        let (mut at, mut last) = (step / 4.0, Vec::new());
        for _ in 0..FRAMES as usize {
            if self.enough() || at > m.length() && at > step {
                return;
            }
            m.seek(at, Duration::ZERO);
            let Some((p, when)) = m.next(true) else { return };
            at = (at + step).max(when + APART);
            let Some(p) = m.draw(&p, &Ask::fit(FRAME, FRAME)) else { return };
            let now = blocks(&p);
            if now.len() == last.len() && now.iter().zip(&last).all(|(a, b)| u8::abs_diff(*a, *b) < 6) {
                continue;
            }
            last = now;
            self.look(p);
        }
    }
}

/// A picture as large as it is read. None for one that has no room for text.
fn open(mut from: impl std::io::Read + std::io::Seek) -> Option<Picture> {
    let (w, h) = Picture::measure(&mut from)?;
    from.rewind().ok()?;
    if w < 24 || h < 12 || w * h < 1500 {
        return None;
    }
    let k = if w * h > LARGE { (PHOTO as f32 / w.max(h) as f32).max((LARGE as f32 / 4.0 / (w * h) as f32).sqrt()) } else { 1.0 };
    let most = (w.max(h) as f32 * k.min(1.0)).ceil() as usize;
    Picture::read(from, &Ask::fit(most, most))
}

/// Without its colours, on white where nothing is, or on black for what is bright.
fn gray(p: Picture) -> Gray {
    let light = |c: u32| ((c >> 16 & 255) * 77 + (c >> 8 & 255) * 150 + (c & 255) * 29) >> 8;
    let clear = p.px.iter().any(|c| c >> 24 < 255);
    let (all, bright) = if clear { p.px.iter().fold((0u64, 0u64), |s, c| (s.0 + u64::from(c >> 24), s.1 + u64::from(light(*c)))) } else { (0, 0) };
    let ground = if clear && bright * 3 > all * 2 { 0 } else { 255 };
    let px = p.px.iter().map(|c| (light(*c) + (255 - (c >> 24)) * ground / 255).min(255) as u8).collect();
    Gray { w: p.w, h: p.h, px }
}

/// How bright each piece of a picture is, to know it again.
fn blocks(p: &Picture) -> Vec<u8> {
    const SIDE: usize = 32;
    let (w, h) = (p.w / SIDE, p.h / SIDE);
    (0..w * h).map(|i| {
        let (x, y) = (i % w * SIDE, i / w * SIDE);
        let all: u32 = (y..y + SIDE).step_by(2).flat_map(|y| p.px[y * p.w + x..][..SIDE].iter().step_by(2)).map(|c| c >> 8 & 255).sum();
        (all / (SIDE * SIDE / 4) as u32) as u8
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_bright_stands_on_black() {
        let of = |px: Vec<u32>| gray(Picture { w: px.len(), h: 1, px }).px;
        assert_eq!(of(vec![0xff00_0000, 0xffff_ffff, 0]), [0, 255, 255]);
        assert_eq!(of(vec![0xffff_ffff, 0x8080_8080, 0]), [255, 128, 0]);
        assert_eq!(of(vec![0xffff_ffff, 0xff00_0000]), [255, 0]);
    }

    /// Reads files with the models of a folder:
    /// `ZEPH_WITH=quick/ ZEPH_FILES=a.png:b.pdf`.
    #[test]
    #[ignore]
    fn read_these() {
        let get = |k: &str| std::env::var(k).unwrap();
        let mut s = Seer { folders: std::env::split_paths(&get("ZEPH_WITH")).collect(), eyes: None };
        for f in std::env::split_paths(&get("ZEPH_FILES")) {
            let f = &*f.to_string_lossy();
            let (from, took) = (Instant::now(), sys::thread_time());
            let t = s.file(f, &|| false).unwrap();
            eprintln!("== {f}: {:.2?} of {:.2?}\n{t}", sys::thread_time() - took, from.elapsed());
        }
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        eprintln!("{}", status.lines().filter(|l| l.starts_with("VmHWM") || l.starts_with("VmRSS")).collect::<Vec<_>>().join(" "));
    }
}
