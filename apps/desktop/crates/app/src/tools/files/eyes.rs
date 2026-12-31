//! Reading the text in pictures, videos, scanned PDFs and embedded document
//! images using the unified `ml` crate, so file search (and the OCR/Clipboard
//! tools) can find and extract text.

use crate::item::Mode;
use crate::launcher::viewer::bytes;
use crate::load;
use crate::models::{self, ON};
use crate::prefs;
use engine::files::{self, Sight, pdf};
use engine::md5;
use engine::models::{OCR, chosen};
use engine::settings::Settings;
use ml::ocr::{Eyes, Gray, Seen};
use paint::{Ask, Picture};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sys::guard::guarded;

/// Bump when OCR extraction changes so files are re-read cleanly.
const HOW: u32 = 2;

/// No longer than this is spent on one picture.
const LATE: Duration = Duration::from_secs(20);
/// It rests after each picture as long as that took, but no longer than this.
const REST: Duration = Duration::from_secs(5);
/// How long it is believed that the computer is plugged in.
const PLUGGED: Duration = Duration::from_secs(5);

/// How long the longer side of a picture may be when it is read.
const PHOTO: usize = 2400;
/// Other pictures may be as large as this, in points.
const LARGE: usize = 6_000_000;
const FRAME: usize = 1280;
/// Points of a page to an inch.
const PAGE: f32 = 170.0;

/// A page with fewer letters is treated as a scanned page.
const WRITTEN: usize = 100;
/// No more text is wanted from one file.
const ENOUGH: usize = 60_000;
/// So many pictures of one document.
const HELD: usize = 40;

/// How video frames are sampled for OCR.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoOcr {
    #[default]
    Adaptive,
    Thorough,
    Balanced,
    Fast,
    Off,
}

impl VideoOcr {
    pub fn from_pref(s: &str) -> VideoOcr {
        match s {
            "Thorough (1 fps)" => VideoOcr::Thorough,
            "Balanced (every 2s)" => VideoOcr::Balanced,
            "Fast (every 5s)" => VideoOcr::Fast,
            "Off" => VideoOcr::Off,
            _ => VideoOcr::Adaptive,
        }
    }

    fn tag(self) -> &'static str {
        match self {
            VideoOcr::Adaptive => "a",
            VideoOcr::Thorough => "t",
            VideoOcr::Balanced => "b",
            VideoOcr::Fast => "f",
            VideoOcr::Off => "o",
        }
    }
}

/// Compute `(step_seconds, max_frames)` for a video of `length_secs` under `mode`.
///
/// Under `Adaptive`:
/// - `< 30 min`: 1 fps (1 frame per second)
/// - `30 min .. 1 hour`: 1 frame per 2 seconds
/// - `1 hour .. 2 hours`: 1 frame per 4 seconds
/// - `>= 2 hours`: 1 frame per 6 seconds
pub fn video_sampling(length_secs: f64, mode: VideoOcr) -> Option<(f64, usize)> {
    if mode == VideoOcr::Off || !length_secs.is_finite() || length_secs <= 0.0 {
        return None;
    }
    let (step, cap) = match mode {
        VideoOcr::Adaptive => {
            let s = if length_secs < 1800.0 {
                1.0
            } else if length_secs < 3600.0 {
                2.0
            } else if length_secs < 7200.0 {
                4.0
            } else {
                6.0
            };
            (s, 2400usize)
        }
        VideoOcr::Thorough => (1.0, 3600),
        VideoOcr::Balanced => (2.0, 2400),
        VideoOcr::Fast => (5.0, 1200),
        VideoOcr::Off => return None,
    };
    let count = ((length_secs / step).ceil() as usize).clamp(1, cap);
    Some((step, count))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Kinds {
    pictures: bool,
    videos: bool,
    pdfs: bool,
    documents: bool,
}

impl Default for Kinds {
    fn default() -> Self {
        Kinds { pictures: true, videos: true, pdfs: true, documents: true }
    }
}

impl Kinds {
    fn from_settings(set: &Settings) -> Kinds {
        Kinds {
            pictures: !prefs::off(set, "files.ocr_kinds", "Pictures"),
            videos: !prefs::off(set, "files.ocr_kinds", "Videos"),
            pdfs: !prefs::off(set, "files.ocr_kinds", "PDFs"),
            documents: !prefs::off(set, "files.ocr_kinds", "Documents"),
        }
    }

    fn allows(self, s: Sight) -> bool {
        match s {
            Sight::Picture => self.pictures,
            Sight::Film => self.videos,
            Sight::Pages => self.pdfs,
            Sight::Inside => self.documents,
        }
    }

    fn bits(self) -> u8 {
        (self.pictures as u8) | ((self.videos as u8) << 1) | ((self.pdfs as u8) << 2) | ((self.documents as u8) << 3)
    }
}

// ---- which networks ------------------------------------------------------------

/// The networks and OCR indexing options, plus a fingerprint that changes when
/// models or options change.
#[derive(Clone, Default, PartialEq)]
struct With {
    folders: Vec<PathBuf>,
    video: VideoOcr,
    kinds: Kinds,
    version: u64,
}

static WITH: Mutex<With> = Mutex::new(With {
    folders: Vec::new(),
    video: VideoOcr::Adaptive,
    kinds: Kinds { pictures: true, videos: true, pdfs: true, documents: true },
    version: 0,
});

fn with() -> With {
    WITH.lock().unwrap().clone()
}

/// Follow the settings. Says whether files are to be read now that were not
/// before, or with different models/options.
pub fn follow(set: &Settings) -> bool {
    let on = models::ocr_enabled(set) && prefs::on(set, ON);
    let new = files::keep_seen(on);
    let mut w = With::default();
    if on {
        let ids = models::chosen(set);
        w.folders = chosen(OCR, &ids.iter().map(String::as_str).collect::<Vec<_>>());
        w.video = VideoOcr::from_pref(prefs::get(set, "files.video_ocr"));
        w.kinds = Kinds::from_settings(set);
        let made = |p: &PathBuf| format!("{}{}", p.file_name().unwrap_or_default().display(), std::fs::read_to_string(p.join("made")).unwrap_or_default());
        let all = md5::hex(format!("{HOW}:{}:{}:{}", w.video.tag(), w.kinds.bits(), w.folders.iter().map(made).collect::<String>()).as_bytes());
        w.version = u64::from_str_radix(&all[..16], 16).unwrap_or(0) | 2;
    }
    let mut now = WITH.lock().unwrap();
    let other = *now != w;
    *now = w;
    (new || other) && !now.folders.is_empty()
}

// ---- shared on-demand helpers for OCR tool & Clipboard ------------------------

/// Run OCR on a decoded `Picture` using `folders` via the shared `ml::Hub`.
pub fn read_picture_lines(p: &Picture, folders: &[PathBuf], stop: &dyn Fn() -> bool) -> Result<Vec<Seen>, String> {
    let eyes = models::hub().ocr(folders)?;
    let g = Gray::from_argb(p.w, p.h, &p.px);
    Ok(eyes.look(&g, stop))
}

/// Run OCR on raw encoded image bytes (PNG/JPEG/WebP/GIF/BMP) and return the plain text.
pub fn read_image_bytes(data: &[u8], folders: &[PathBuf], stop: &dyn Fn() -> bool) -> Result<String, String> {
    let Some(p) = open(std::io::Cursor::new(data)) else { return Ok(String::new()) };
    let lines = read_picture_lines(&p, folders, stop)?;
    Ok(lines.into_iter().map(|s| s.text.trim().to_string()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n"))
}

/// Decode a picture (or first frame/page/embedded image) from any supported file
/// so the OCR tool can display and crop it interactively.
pub fn load_picture(path: &str) -> Option<Picture> {
    match Sight::of(path) {
        Sight::Picture => {
            let f = std::fs::File::open(path).ok()?;
            open(f)
        }
        Sight::Pages => {
            let b = bytes(path)?;
            let d = pages::Doc::open(&b, &|| false)?;
            let (w, h) = d.size(0)?;
            let k = (PAGE / 72.0).min(PHOTO as f32 / w.max(h));
            d.draw(0, &Ask::fit((w * k) as usize, (h * k) as usize), &|| false)
        }
        Sight::Film => {
            let mut m = film::Movie::open(path)?;
            let at = (m.length() * 0.1).min(5.0);
            m.seek(at, Duration::ZERO);
            let (p, _) = m.next(true)?;
            m.draw(&p, &Ask::fit(FRAME, FRAME))
        }
        Sight::Inside => {
            let mut first = None;
            files::pictures_in(path, &mut |d| {
                first = open(std::io::Cursor::new(d));
                first.is_none()
            });
            first
        }
    }
}

/// Run full-file OCR (image, PDF, video, or embedded document images) on demand
/// without background pacing sleeps.
pub fn read_file_text(path: &str, folders: &[PathBuf], video: VideoOcr, stop: &dyn Fn() -> bool) -> Result<String, String> {
    let eyes = models::hub().ocr(folders)?;
    let mut seer = Seer {
        folders: folders.to_vec(),
        video,
        kinds: Kinds::default(),
        pace: false,
        eyes: Some(eyes),
    };
    Ok(seer.file(path, stop).unwrap_or_default())
}

// ---- background reading --------------------------------------------------------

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
        let mut seer = Seer { folders: w.folders.clone(), video: w.video, kinds: w.kinds, pace: true, eyes: None };
        new |= files::read_seen(
            changed,
            w.version,
            &mut |path, stop| {
                let from = sys::thread_time();
                let t = seer.file(path, stop);
                load::bill(Mode::Files, from);
                t
            },
            &halt,
        );
        let used = seer.eyes.is_some();
        drop(seer);
        if used {
            models::hub().unload(ml::Kind::Ocr);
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
    video: VideoOcr,
    kinds: Kinds,
    /// True for background indexing (rests between frames), false for interactive on-demand OCR.
    pace: bool,
    eyes: Option<Arc<Eyes>>,
}

impl Seer {
    /// All text in a file, or none when it was told to stop. What cannot be
    /// read has none.
    fn file(&mut self, path: &str, stop: &dyn Fn() -> bool) -> Option<String> {
        let sight = Sight::of(path);
        if !self.kinds.allows(sight) {
            return Some(String::new());
        }
        let t = Text { eyes: RefCell::new(self), out: RefCell::default(), stop };
        let _ = guarded(|| match sight {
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

    /// Add what a picture says, and rest when running in background indexing mode.
    fn look(&self, p: Picture) {
        let from = Instant::now();
        let g = gray(p);
        let (eyes, pace) = {
            let mut seer = self.eyes.borrow_mut();
            if seer.eyes.is_none() {
                seer.eyes = models::hub().ocr(&seer.folders).ok();
            }
            (seer.eyes.clone(), seer.pace)
        };
        let Some(eyes) = eyes else { return };
        let all = eyes.look(&g, &|| (self.stop)() || from.elapsed() > LATE);
        drop(g);
        let mut out = self.out.borrow_mut();
        // A film shows the same for long.
        let had = out.len().saturating_sub(4000);
        let had = (had..=out.len()).find(|i| out.is_char_boundary(*i)).map_or(String::new(), |i| out[i..].to_string());
        for l in all.iter().map(|s| s.text.trim()).filter(|l| !l.is_empty() && !had.lines().any(|h| h == *l)) {
            *out += l;
            out.push('\n');
        }
        drop(out);
        if pace {
            let rest = from.elapsed().min(REST);
            let from = Instant::now();
            while from.elapsed() < rest && !(self.stop)() {
                std::thread::sleep(Duration::from_millis(50).min(rest));
            }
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
        let mode = self.eyes.borrow().video;
        let Some(mut m) = film::Movie::open(path) else { return };
        let Some((step, max_frames)) = video_sampling(m.length(), mode) else { return };
        let (mut at, mut last) = (step * 0.25, Vec::new());
        for _ in 0..max_frames {
            if self.enough() || (at > m.length() && at > step) {
                return;
            }
            m.seek(at, Duration::ZERO);
            let Some((p, when)) = m.next(true) else { return };
            at = (at + step).max(when + step);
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
pub fn open(mut from: impl std::io::Read + std::io::Seek) -> Option<Picture> {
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
pub fn gray(p: Picture) -> Gray {
    Gray::from_argb(p.w, p.h, &p.px)
}

/// How bright each piece of a picture is, to know it again.
fn blocks(p: &Picture) -> Vec<u8> {
    const SIDE: usize = 32;
    let (w, h) = (p.w / SIDE, p.h / SIDE);
    (0..w * h)
        .map(|i| {
            let (x, y) = (i % w * SIDE, i / w * SIDE);
            let all: u32 = (y..y + SIDE).step_by(2).flat_map(|y| p.px[y * p.w + x..][..SIDE].iter().step_by(2)).map(|c| c >> 8 & 255).sum();
            (all / (SIDE * SIDE / 4) as u32) as u8
        })
        .collect()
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

    #[test]
    fn adaptive_video_sampling_scales_with_length() {
        // Under 30 minutes -> 1 fps
        let (step, n) = video_sampling(600.0, VideoOcr::Adaptive).unwrap();
        assert_eq!((step, n), (1.0, 600));
        // 30-60 minutes -> 1 frame per 2s
        let (step, n) = video_sampling(3000.0, VideoOcr::Adaptive).unwrap();
        assert_eq!((step, n), (2.0, 1500));
        // 1-2 hours -> 1 frame per 4s
        let (step, n) = video_sampling(5400.0, VideoOcr::Adaptive).unwrap();
        assert_eq!((step, n), (4.0, 1350));
        // Over 2 hours -> 1 frame per 6s
        let (step, _) = video_sampling(9000.0, VideoOcr::Adaptive).unwrap();
        assert_eq!(step, 6.0);
        // Off returns None
        assert!(video_sampling(600.0, VideoOcr::Off).is_none());
    }

    /// Reads files with the models of a folder:
    /// `ZEPH_WITH=quick/ ZEPH_FILES=a.png:b.pdf`.
    #[test]
    #[ignore]
    fn read_these() {
        let get = |k: &str| std::env::var(k).unwrap();
        let mut s = Seer { folders: std::env::split_paths(&get("ZEPH_WITH")).collect(), video: VideoOcr::Adaptive, kinds: Kinds::default(), pace: false, eyes: None };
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
