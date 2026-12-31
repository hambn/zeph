//! Documents, page by page. One is open only while it is looked at: with the
//! thread that has it goes all that it took.

use super::show::{About, Line, News, next};
use crate::load;
use pages::Doc;
use paint::{Ask, Picture};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use sys::{Map, guard};

/// Larger ones are not read as a whole.
const WHOLE: u64 = 64 << 20;
/// Longer than this takes no preview.
const PREVIEW: Duration = Duration::from_secs(4);

/// What is in memory stays as it is, also if the file is written anew.
fn bytes(path: &str) -> Option<Map> {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file() && m.len() > 0)?;
    if m.len() > WHOLE { Map::file(Path::new(path)).ok() } else { std::fs::read(path).ok().map(Map::of) }
}

/// The first page, for a preview.
pub fn first(path: &str, w: usize, h: usize) -> Option<Picture> {
    let p = guard::apart(load::billed(|| {
        let from = Instant::now();
        let over = || from.elapsed() > PREVIEW;
        let b = bytes(path)?;
        Doc::open(&b, &over)?.draw(0, &Ask::fit(w, h), &over)
    }));
    sys::trim_memory();
    p
}

/// Draw what is wished for until it is no longer looked at. Says whether it
/// could be opened.
pub fn run(line: &Line, path: &str, tell: &dyn Fn(News)) -> bool {
    let mut opened = false;
    let done = guard::guarded(|| {
        let Some(b) = bytes(path) else { return };
        let Some(d) = Doc::open(&b, &|| line.lock().over) else { return };
        opened = true;
        let mut told = None;
        let mut about = |page: usize| {
            let size = d.size(page);
            if told != Some(size) {
                told = Some(size);
                tell(News::About(About { size, pages: d.pages(), ..About::default() }));
            }
        };
        about(0);
        while let Some((shot, turn)) = next(line) {
            let start = Instant::now();
            let p = d.draw(shot.page, &shot.ask(), &|| line.turn.load(Relaxed) != turn);
            if p.is_none() && line.turn.load(Relaxed) != turn {
                line.again(shot);
                continue;
            }
            about(shot.page);
            // One that cannot be drawn is as empty as it would be on paper.
            let p = p.unwrap_or_else(|| Picture { w: 1, h: 1, px: vec![0xffff_ffff] });
            tell(News::Made(p, shot, start.elapsed()));
        }
    });
    if done.is_none() && opened {
        tell(News::Cannot);
    }
    sys::trim_memory();
    opened || line.lock().over
}
