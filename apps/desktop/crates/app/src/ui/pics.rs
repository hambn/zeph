//! Pictures on screen: icons decoded as they are needed, photos and
//! thumbnails on another thread.

use crate::item::Icon;
use crate::launcher::{App, viewer};
use crate::work::{Done, Lane, Work};
use engine::{files, icons, mime, net};
use paint::{Ask, Picture};
use std::collections::HashMap;
use std::fs::File;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use sys::guard::guarded;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Icon(String, u16),
    Photo(String, u16, u16),
}

enum Slot {
    Ready(Rc<Picture>, u64),
    Coming,
    Missing,
}

pub struct Pics {
    map: HashMap<Key, Slot>,
    bytes: usize,
    tick: u64,
    /// Time left in this frame for reading icons.
    left: Option<Duration>,
    /// Something was left out of this frame; draw another.
    pub more: bool,
}

/// What isn't on screen any more goes from here on.
const LIMIT: usize = 5 << 19;

impl Pics {
    pub fn new() -> Pics {
        Pics { map: HashMap::new(), bytes: 0, tick: 0, left: None, more: false }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// `whole`: draw everything now, however long it takes.
    pub fn begin(&mut self, whole: bool) {
        self.tick += 1;
        self.more = false;
        self.left = (!whole).then(|| Duration::from_millis(4));
        if self.bytes > LIMIT {
            let mut ages: Vec<u64> = self.map.values().filter_map(|s| if let Slot::Ready(_, t) = s { Some(*t) } else { None }).collect();
            ages.sort_unstable();
            let cut = ages[ages.len() / 2].min(self.tick - 1);
            self.drop_before(cut);
        }
    }

    fn drop_before(&mut self, cut: u64) {
        let bytes = &mut self.bytes;
        self.map.retain(|_, s| match s {
            Slot::Ready(p, t) if *t <= cut => {
                *bytes -= p.px.len() * 4;
                false
            }
            _ => true,
        });
    }

    /// Keep only what this many of the latest frames used.
    pub fn trim(&mut self, frames: u64) {
        self.drop_before(self.tick.saturating_sub(frames));
        self.map.retain(|_, s| matches!(s, Slot::Ready(..)));
        self.map.shrink_to_fit();
    }

    /// The first icon of these that the theme has. `size` in device pixels.
    pub fn icon(&mut self, names: &[String], size: usize) -> Option<Rc<Picture>> {
        let key = Key::Icon(names.first()?.clone(), size as u16);
        match self.map.get_mut(&key) {
            Some(Slot::Ready(p, t)) => {
                *t = self.tick;
                return Some(p.clone());
            }
            Some(_) => return None,
            None => {}
        }
        if self.left.is_some_and(|l| l.is_zero()) {
            self.more = true;
            return None;
        }
        let start = Instant::now();
        let path = names.iter().find_map(|n| icons::find(n, size as u32)).or_else(|| icons::find("application-x-executable", size as u32));
        let p = path.and_then(|p| guarded(|| Picture::read(File::open(p).ok()?, &Ask::fit(size, size)))?).map(|p| if p.w == size && p.h == size { p } else { p.fitted(size, size, true) });
        self.left = self.left.map(|l| l.saturating_sub(start.elapsed()));
        self.put(key, p)
    }

    fn put(&mut self, key: Key, p: Option<Picture>) -> Option<Rc<Picture>> {
        match p {
            Some(p) => {
                self.bytes += p.px.len() * 4;
                let p = Rc::new(p);
                self.map.insert(key, Slot::Ready(p.clone(), self.tick));
                Some(p)
            }
            None => {
                self.map.insert(key, Slot::Missing);
                None
            }
        }
    }

    /// A picture file, or what stands for another kind of file, no larger
    /// than `w` by `h`. `None` until it is ready; the second value says it
    /// never will be.
    pub fn photo(&mut self, work: &mut Work, path: &str, w: usize, h: usize) -> (Option<Rc<Picture>>, bool) {
        let key = Key::Photo(path.to_string(), w as u16, h as u16);
        match self.map.get_mut(&key) {
            Some(Slot::Ready(p, t)) => {
                *t = self.tick;
                return (Some(p.clone()), false);
            }
            Some(Slot::Missing) => return (None, true),
            Some(Slot::Coming) => return (None, false),
            None => {}
        }
        self.map.insert(key.clone(), Slot::Coming);
        let path = path.to_string();
        let far = path.starts_with("https://");
        let job = move || {
            let p = load(&path, w, h);
            Some(Box::new(move |a: &mut App| {
                a.kit.pics.put(key, p);
            }) as Done)
        };
        // A slow site holds up neither the files here nor other sites.
        if far { work.apart(job) } else { work.run(Lane::Look, job) }
        (None, false)
    }

    /// Have these files' pictures in the sizes asked for right now, made from
    /// larger ones that are here already.
    pub fn sooner(&mut self, icons: &[Icon], sizes: [usize; 2]) {
        for (n, i) in icons.iter().enumerate() {
            let (Icon::File(path, _), px) = (i, sizes[n.min(1)]) else { continue };
            let key = Key::Photo(path.clone(), px as u16, px as u16);
            if matches!(self.map.get(&key), Some(Slot::Ready(..))) {
                continue;
            }
            let large = self.map.iter().find_map(|(k, s)| match (k, s) {
                (Key::Photo(p, ..), Slot::Ready(pic, _)) if p == path && pic.w.max(pic.h) >= px => Some(pic.clone()),
                _ => None,
            });
            if let Some(p) = large {
                self.put(key, Some(p.fitted(px, px, false)));
            }
        }
    }

    /// The largest there is of this file, whatever it was made for.
    pub fn best(&self, path: &str) -> Option<Rc<Picture>> {
        let of = |(k, s): (&Key, &Slot)| match (k, s) {
            (Key::Photo(p, ..), Slot::Ready(pic, _)) if p == path => Some(pic.clone()),
            _ => None,
        };
        self.map.iter().filter_map(of).max_by_key(|p| p.w * p.h)
    }

    /// A picture made elsewhere, such as a window's preview.
    pub fn keep(&mut self, name: &str, p: Picture) {
        let key = Key::Photo(name.to_string(), 0, 0);
        if let Some(Slot::Ready(old, _)) = self.map.remove(&key) {
            self.bytes -= old.px.len() * 4;
        }
        self.put(key, Some(p));
    }

    pub fn kept(&mut self, name: &str) -> Option<Rc<Picture>> {
        match self.map.get_mut(&Key::Photo(name.to_string(), 0, 0))? {
            Slot::Ready(p, t) => {
                *t = self.tick;
                Some(p.clone())
            }
            _ => None,
        }
    }
}

fn load(path: &str, w: usize, h: usize) -> Option<Picture> {
    if path.starts_with("https://") {
        return load(net::picture(path)?.to_str()?, w, h);
    }
    let kind = mime::of(path);
    let small = w.max(h) <= 256;
    let ready = small.then(|| files::thumbnail(path, 256)).flatten();
    let own = (kind.starts_with("image/") || looks_drawn(path)) && std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() < 300 << 20);
    let read = |from: PathBuf| guarded(|| Picture::read(File::open(from).ok()?, &Ask::fit(w, h)))?;
    // What we cannot read ourselves, the system may.
    if kind == "application/pdf" && ready.is_none() && let Some(p) = viewer::first(path, w, h) {
        return Some(p);
    }
    if kind.starts_with("video/") && ready.is_none() {
        let p = guarded(|| film::poster(path, w, h)).flatten();
        sys::trim_memory();
        if p.is_some() {
            return p;
        }
    }
    let p = ready.or_else(|| own.then(|| path.into())).and_then(read).or_else(|| read(files::thumbnail(path, w.max(h) as u32)?))?;
    Some(if p.w <= w && p.h <= h { p } else { p.fitted(w, h, false) })
}

/// A picture whatever its name says: players leave covers without an ending.
fn looks_drawn(path: &str) -> bool {
    use std::io::Read;
    let mut b = [0; 4];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut b)).is_ok() && (b.starts_with(b"\x89PNG") || b.starts_with(&[0xff, 0xd8]) || b.starts_with(b"BM"))
}

/// Files a preview can be drawn for.
pub fn has_photo(path: &str) -> bool {
    let m = mime::of(path);
    (m.starts_with("image/") || m.starts_with("video/") || m == "application/pdf") && !files::asleep(path)
}
