//! What files say about themselves, kept ready to be searched.
//!
//! Reading that from ten thousand photos takes a while, and finding a song by
//! who sings it should not. So there is a third list, as `keeper` makes them.
//! A line goes on with the file's name, what a row shows of it, and what is only
//! searched. Those with letters beyond ASCII are followed by the same in plain
//! ones, in the same order.

use super::keeper::{Kept, STAMP, Taker, when};
use super::{tags, text};
use crate::search;
use std::time::Duration;

pub const LIST: &str = "details";

// ---- lines -------------------------------------------------------------------

/// Between two parts of a line.
const NEXT: char = '\0';
/// One file that says something.
pub struct Line<'a> {
    /// When it changed, in seconds.
    pub time: u64,
    pub name: &'a str,
    pub shown: &'a str,
    pub more: &'a str,
    /// The three in small letters without accents, unless changing the case is
    /// all there is to do.
    pub plain: Option<[&'a str; 3]>,
}

impl<'a> Line<'a> {
    pub fn of(l: &'a [u8]) -> Option<Line<'a>> {
        let time = when(l)?;
        let mut p = std::str::from_utf8(l.get(STAMP..)?).ok()?.split(NEXT);
        let (name, shown, more) = (p.next()?, p.next()?, p.next()?);
        Some(Line { time, name, shown, more, plain: p.next().and_then(|n| Some([n, p.next()?, p.next()?])) })
    }
}

fn put_tags(out: &mut Vec<u8>, name: &str, t: &tags::Tags) {
    let (shown, more) = t.lines();
    let all = [name, &shown, &more].join("\0");
    out.extend(all.as_bytes());
    if !all.is_ascii() {
        for p in [name, &shown, &more] {
            out.push(NEXT as u8);
            out.extend(search::fold(p).into_bytes());
        }
    }
}

// ---- keeping it ----------------------------------------------------------------

struct Own;

impl Taker for Own {
    const LIST: &'static str = LIST;
    const LONG: Duration = Duration::from_secs(20);

    fn version(&self) -> u64 {
        1
    }

    fn may(&self, end: &str) -> bool {
        tags::may(end)
    }

    fn take(&mut self, path: &str, name: &str, out: &mut Vec<u8>, _: &dyn Fn() -> bool) -> bool {
        if let Some((mut f, m)) = text::open(path) {
            let t = tags::read(&mut f, m.len());
            if t.any() {
                put_tags(out, name, &t);
            }
        }
        true
    }
}

static KEPT: Kept = Kept::new(LIST, true);

/// Whether details are kept at all. What there is goes when they are not.
pub fn keep_details(on: bool) {
    KEPT.keep(on);
}

/// Read what is new. `changed` says that the list of files is another one. This
/// can take minutes the first time. True when there is more to find.
pub fn read_details(changed: bool) -> bool {
    KEPT.read(&mut Own, changed, &|| false)
}

/// Whether everything was read once, so that only little is left to do.
pub fn has_details() -> bool {
    KEPT.is_whole()
}

#[cfg(test)]
pub mod tests;
