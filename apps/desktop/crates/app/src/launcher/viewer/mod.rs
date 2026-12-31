//! Looking closely at a file: larger, a part of it, another page, or played.
//! It is there only while something of that is wanted.

mod input;
mod leaves;
mod show;

use super::{App, Hit};
use crate::item::What;
use crate::ui::pics;
use crate::ui::spring::Spring;
use engine::clips::Kind as Clips;
use engine::files::Item;
use engine::mime;
use paint::Picture;
use paint::canvas::{Rect, rect};
use show::{Shot, Show};
pub use input::TRACK;
pub use leaves::{bytes, first};
pub use show::{About, News};
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Still,
    Pages,
    Film,
}

fn kind(path: &str) -> Kind {
    match mime::of(path) {
        "application/pdf" => Kind::Pages,
        m if m.starts_with("video/") => Kind::Film,
        _ => Kind::Still,
    }
}

/// What its buttons and keys do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look {
    Close,
    /// Larger or smaller by this much.
    Zoom(f32),
    /// As large as fits, or closer if it is that already.
    Fit,
    /// So many pages on.
    Page(i32),
    Play,
}

/// A place on its way to another.
#[derive(Clone, Copy)]
pub struct Moves([Spring; 4]);

impl Moves {
    fn at_once(r: Rect) -> Moves {
        Moves([r.x, r.y, r.w, r.h].map(|v| Spring::new(v, 26.0)))
    }

    fn go(&mut self, r: Rect) {
        self.0.iter_mut().zip([r.x, r.y, r.w, r.h]).for_each(|(s, v)| s.to = v);
    }

    fn jump(&mut self, r: Rect) {
        self.0.iter_mut().zip([r.x, r.y, r.w, r.h]).for_each(|(s, v)| s.jump(v));
    }

    pub fn now(&self) -> Rect {
        let [x, y, w, h] = self.0.map(|s| s.at);
        rect(x, y, w, h)
    }

    fn goal(&self) -> Rect {
        let [x, y, w, h] = self.0.map(|s| s.to);
        rect(x, y, w, h)
    }

    fn moving(&self) -> bool {
        self.0.iter().any(Spring::moving)
    }

    fn step(&mut self, dt: f32) {
        self.0.iter_mut().for_each(|s| s.step(dt, 0.2));
    }
}

/// Held by the pointer, to be moved about.
struct Grip {
    from: (f32, f32),
    last: (f32, f32),
    moved: bool,
    /// It is the second click.
    twice: bool,
}

pub struct Viewer {
    pub path: String,
    pub kind: Kind,
    /// In front of all that is below the field, and not beside the list.
    pub large: bool,
    /// How much of that is there, from 0 to 1.
    pub grow: Spring,
    /// What is seen of it, and where the whole of it would be.
    pub frame: Moves,
    pub picture: Moves,
    /// Its place beside the list, where it fits.
    side: Rect,
    /// Any size, by how much larger than what fits, and the point in the middle.
    zoom: f32,
    middle: (f32, f32),
    pub about: Option<About>,
    pub page: usize,
    whole: Option<Rc<Picture>>,
    /// A part of it in full sharpness.
    part: Option<(Rc<Picture>, Shot)>,
    asked: (Option<Shot>, Option<Shot>),
    /// Making a part takes no time worth waiting for.
    quick: bool,
    show: Option<Show>,
    grip: Option<Grip>,
    /// Wheels that went on at the end of a page.
    beyond: f32,
    pub playing: bool,
    pub at: f64,
    /// It cannot be shown any better than by the picture there was.
    pub cannot: bool,
    /// Pixels for each logical one.
    scale: f32,
}

/// Where it may be when it is large.
pub const ROOM: Rect = super::view::ROOM;

impl Viewer {
    fn new(path: String, side: Rect, whole: Option<Rc<Picture>>, scale: f32) -> Viewer {
        Viewer {
            kind: kind(&path),
            path,
            large: false,
            grow: Spring::new(0.0, 26.0),
            frame: Moves::at_once(side),
            picture: Moves::at_once(side),
            side,
            zoom: 1.0,
            middle: (0.5, 0.5),
            about: None,
            page: 0,
            whole,
            part: None,
            asked: (None, None),
            quick: false,
            show: None,
            grip: None,
            beyond: 0.0,
            playing: false,
            at: 0.0,
            cannot: false,
            scale,
        }
    }

    pub fn pages(&self) -> usize {
        self.about.as_ref().map_or(1, |a| a.pages.max(1))
    }

    fn size(&self) -> Option<(f32, f32)> {
        self.about.as_ref().and_then(|a| a.size)
    }

    /// Whether it has as much to show as is asked for, however large.
    fn drawn(&self) -> bool {
        self.kind == Kind::Pages || (self.about.is_some() && self.size().is_none())
    }

    /// Its size where it fits.
    fn fit(&self) -> (f32, f32) {
        if !self.large {
            return (self.side.w, self.side.h);
        }
        let shape = self.whole.as_ref().map(|p| (p.w as f32, p.h as f32));
        let Some((w, h)) = self.size().or(shape) else { return (120.0, 120.0) };
        let k = (ROOM.w / w).min(ROOM.h / h);
        // One pixel of it is never more than one of the screen, unless asked.
        let k = if self.drawn() || self.size().is_none() { k } else { k.min(1.0 / self.scale) };
        (w * k, h * k)
    }

    /// How much closer one can go.
    fn most(&self) -> f32 {
        if self.drawn() {
            return 16.0;
        }
        let one = self.size().map_or(1.0, |s| s.0 / (self.fit().0 * self.scale).max(1.0));
        (one * 8.0).max(4.0)
    }

    pub fn close_up(&self) -> bool {
        self.zoom > 1.001
    }

    /// How large its pixels are, in those of the screen.
    pub fn percent(&self) -> u32 {
        let w = self.fit().0 * self.zoom;
        let one = if self.drawn() { None } else { self.size().map(|s| w * self.scale / s.0) };
        (one.unwrap_or(self.zoom) * 100.0).round() as u32
    }

    /// Where all of it goes, and what is seen of that.
    fn places(&mut self) -> (Rect, Rect) {
        let room = if self.large { ROOM } else { self.side };
        let (w, h) = self.fit();
        let (w, h) = (w * self.zoom, h * self.zoom);
        let one = |at: f32, long: f32, size: f32, m: &mut f32| {
            if size <= long + 0.5 {
                *m = 0.5;
            } else {
                *m = m.clamp(long / 2.0 / size, 1.0 - long / 2.0 / size);
            }
            at + long / 2.0 - *m * size
        };
        let x = one(room.x, room.w, w, &mut self.middle.0);
        let y = one(room.y, room.h, h, &mut self.middle.1);
        let all = rect(x, y, w, h);
        (all, all.intersect(&room))
    }

    /// Go where it belongs now.
    fn aim(&mut self, at_once: bool) {
        let (all, seen) = self.places();
        if at_once {
            (self.picture.jump(all), self.frame.jump(seen));
        } else {
            (self.picture.go(all), self.frame.go(seen));
        }
    }

    /// Closer or further away, with what is at this point staying there.
    fn zoom_at(&mut self, by: f32, at: Option<(f32, f32)>) {
        let zoom = (self.zoom * by).clamp(1.0, self.most());
        // A little over the smallest is the smallest.
        let zoom = if zoom < 1.02 { 1.0 } else { zoom };
        let room = if self.large { ROOM } else { self.side };
        let (cx, cy) = room.center();
        let (x, y) = at.unwrap_or((cx, cy));
        let old = self.places().0;
        let k = zoom / self.zoom;
        let new = |mid: f32, p: f32, from: f32, long: f32| ((p - from) * k + mid - p) / (long * k);
        self.middle = (new(cx, x, old.x, old.w), new(cy, y, old.y, old.h));
        self.zoom = zoom;
        self.aim(false);
    }

    fn move_by(&mut self, dx: f32, dy: f32, at_once: bool) {
        let all = self.places().0;
        self.middle.0 += dx / all.w.max(1.0);
        self.middle.1 += dy / all.h.max(1.0);
        self.aim(at_once);
    }

    /// Pages are opened at their width, as they are there to be read.
    fn begin_page(&mut self, bottom: bool) {
        let (w, _) = self.fit();
        self.zoom = (ROOM.w * 0.8 / w).clamp(1.0, 3.0);
        self.middle = (0.5, if bottom { 1.0 } else { 0.0 });
    }

    fn enlarge(&mut self) {
        self.large = true;
        self.grow.to = 1.0;
        self.zoom = 1.0;
        self.middle = (0.5, 0.5);
        if self.kind == Kind::Pages {
            self.begin_page(false);
        }
        self.aim(false);
        self.playing = !self.cannot;
        if let Some(s) = &self.show {
            s.play(true);
        }
    }

    fn shrink(&mut self) {
        self.large = false;
        self.grow.to = 0.0;
        self.zoom = 1.0;
        self.aim(false);
        self.playing = false;
        if let Some(s) = &self.show {
            s.play(false);
        }
    }

    fn turn_to(&mut self, page: usize, bottom: bool) -> bool {
        if page >= self.pages() || page == self.page {
            return false;
        }
        self.page = page;
        self.part = None;
        if self.large {
            self.middle.1 = if bottom { 1.0 } else { 0.0 };
            self.aim(true);
        }
        true
    }

    /// Move on. Says whether there is more to come.
    pub(super) fn step(&mut self, dt: f32, animate: bool) -> bool {
        if !animate {
            self.grow.jump(self.grow.to);
            (self.picture.jump(self.picture.goal()), self.frame.jump(self.frame.goal()));
        }
        self.grow.step(dt, 0.004);
        self.picture.step(dt);
        self.frame.step(dt);
        self.grow.moving() || self.picture.moving() || self.frame.moving()
    }

    /// Nothing is left of it but what the panel shows anyway.
    pub(super) fn is_done(&self) -> bool {
        !self.large && !self.close_up() && self.page == 0 && !self.grow.moving() && !self.picture.moving() && self.grip.is_none()
    }

    /// Ask for what is needed to have it sharp where it is.
    fn settle(&mut self, work: &crate::work::Work) {
        let s = self.scale;
        let px = |v: f32| (v * s).round().max(1.0);
        let (w, h) = self.fit();
        let page = self.page;
        let had = self.whole.as_ref().map_or(0.0, |p| p.w as f32);
        let own = self.size().map(|s| s.0).filter(|_| !self.drawn());
        let film = self.about.as_ref().is_some_and(|a| a.film);
        // Large ones and other pages; the panel has its own of the first.
        let whole = Shot { page, w: px(if self.large { w } else { self.side.w }) as usize, h: px(if self.large { h } else { self.side.h }) as usize, part: None };
        let needs = self.large || page > 0;
        let all = self.picture.goal();
        let seen = self.frame.goal().intersect(&all);
        let better = px(all.w) > had.max(1.0) * 1.02 && own.is_none_or(|o| o > had * 1.02);
        let part = (self.close_up() && better && seen.w > 1.0 && seen.h > 1.0).then(|| {
            let part = [(seen.x - all.x) / all.w, (seen.y - all.y) / all.h, (seen.right() - all.x) / all.w, (seen.bottom() - all.y) / all.h].map(|v| v.clamp(0.0, 1.0));
            // More than there is would only take longer.
            let k = own.map_or(1.0, |o| (o / px(all.w)).min(1.0));
            Shot { page, w: (px(seen.w) * k).round().max(1.0) as usize, h: (px(seen.h) * k).round().max(1.0) as usize, part: Some(part) }
        });
        if self.cannot || (!needs && part.is_none() && self.show.is_none()) {
            return;
        }
        let path = &self.path;
        let kind = self.kind;
        let play = self.playing;
        let show = self.show.get_or_insert_with(|| {
            let s = Show::new(work, path, kind);
            s.play(play);
            s
        });
        if part != self.asked.1 {
            // What is made of a film is made again and again as it is.
            show.part(part, !self.quick);
            self.asked.1 = part;
            if part.is_none() && !film {
                self.part = None;
            }
        }
        if needs && self.asked.0 != Some(whole) {
            show.whole(whole);
            self.asked.0 = Some(whole);
        }
    }

    /// What to draw: the pictures, from the one below to the one on top, each
    /// where it goes.
    pub fn layers(&self) -> Vec<(Rc<Picture>, Rect)> {
        let all = self.picture.now();
        let mut v = Vec::new();
        if let Some(p) = &self.whole {
            v.push((p.clone(), all));
        }
        if let Some((p, Shot { part: Some(t), .. })) = &self.part {
            let r = rect(all.x + t[0] * all.w, all.y + t[1] * all.h, (t[2] - t[0]) * all.w, (t[3] - t[1]) * all.h);
            let f = self.frame.now();
            if r.x <= f.x + 0.3 && r.y <= f.y + 0.3 && r.right() >= f.right() - 0.3 && r.bottom() >= f.bottom() - 0.3 {
                v.clear();
            }
            v.push((p.clone(), r));
        }
        v
    }

    pub fn has_picture(&self) -> bool {
        self.whole.is_some()
    }

    fn take(&mut self, p: Picture, s: Shot) {
        let p = Rc::new(p);
        if s.part.is_some() {
            self.part = Some((p, s));
        } else {
            self.whole = Some(p);
            if self.asked.1.is_none() {
                self.part = None;
            }
        }
    }

    fn news(&mut self, n: News) {
        match n {
            News::About(x) => {
                let first = self.about.is_none();
                self.about = Some(x);
                // Its shape was not known when it was opened.
                if first && self.large && self.kind == Kind::Pages && self.page == 0 && self.middle.1 == 0.0 {
                    self.begin_page(false);
                }
                let still = !self.grow.moving();
                self.aim(still && !self.close_up());
            }
            News::Made(p, s, took) => {
                self.quick = took < Duration::from_millis(35);
                if s.page != self.page {
                    return;
                }
                // It was moved on since.
                if s.part.is_some() && self.asked.1.is_none() {
                    return;
                }
                let first = self.whole.is_none();
                self.take(p, s);
                if first {
                    self.aim(true);
                }
            }
            News::Frame => {
                if let Some((p, s, at)) = self.show.as_ref().and_then(Show::frame) {
                    self.take(p, s);
                    self.at = at;
                }
            }
            News::Ended => {
                self.playing = false;
                // The last picture begins a little before the end.
                self.at = self.about.as_ref().map_or(self.at, |a| a.length);
            }
            News::Cannot => (self.cannot, self.playing) = (true, false),
        }
    }
}

fn viewable(i: &Item) -> Option<String> {
    (!i.dir && pics::has_photo(&i.path)).then(|| i.path.clone())
}

impl App {
    /// The file that would be looked at closely.
    pub fn viewed(&self) -> Option<String> {
        if !self.picks.items.is_empty() {
            return None;
        }
        match self.browser.as_ref().filter(|b| b.focus) {
            Some(b) if b.picked.is_empty() => b.items.get(b.at).and_then(viewable),
            Some(_) => None,
            None => self.row_viewed(self.list.sel),
        }
    }

    fn row_viewed(&self, i: usize) -> Option<String> {
        let path = match &self.list.rows.get(i)?.what {
            What::File(i) => return viewable(i),
            What::Clip(id) => {
                let clips = &self.tools.clipboard.clips;
                let c = clips.get(*id)?;
                match c.kind {
                    Clips::Image => clips.path(c).to_string_lossy().into_owned(),
                    Clips::Files if c.text.lines().count() == 1 => c.text.trim().to_string(),
                    _ => return None,
                }
            }
            _ => return None,
        };
        pics::has_photo(&path).then_some(path)
    }

    pub fn looks_closely(&self) -> bool {
        self.viewer.as_ref().is_some_and(|v| v.large)
    }

    /// Something else is selected, or nothing.
    pub(super) fn keep_viewer(&mut self) {
        let Some(v) = &self.viewer else { return };
        let (large, path) = (v.large, self.viewed());
        if path.as_ref() == Some(&v.path) {
            return;
        }
        self.viewer = None;
        if let Some(p) = path.filter(|_| large) {
            self.view(p);
            let v = self.viewer.as_mut().unwrap();
            v.enlarge();
            v.grow.jump(1.0);
            v.aim(true);
        }
    }

    /// Have a viewer for this file, as it is beside the list.
    fn view(&mut self, path: String) -> &mut Viewer {
        if self.viewer.as_ref().is_none_or(|v| v.path != path) {
            let find = |h: Hit| self.pointer.hits.iter().rev().find(|x| x.1 == h).map(|x| x.0);
            let inside = self.browser.as_ref().filter(|b| b.focus).map(|b| b.at);
            let row = inside.map_or(Hit::Row(self.list.sel), Hit::Inside);
            let whole = self.kit.pics.best(&path);
            let side = find(Hit::Photo).or_else(|| {
                // From the middle of its row, in its own shape.
                let r = find(row)?;
                let p = whole.as_ref()?;
                let k = (r.w / p.w as f32).min(r.h / p.h as f32);
                let (x, y) = r.center();
                let (w, h) = (p.w as f32 * k, p.h as f32 * k);
                Some(rect(x - w / 2.0, y - h / 2.0, w, h))
            });
            let (x, y) = ROOM.center();
            self.viewer = Some(Viewer::new(path, side.unwrap_or(rect(x - 20.0, y - 20.0, 40.0, 40.0)), whole, self.scale));
        }
        self.dirty = true;
        self.viewer.as_mut().unwrap()
    }

    pub fn viewer_does(&mut self, l: Look) {
        self.dirty = true;
        let at = self.pointer.at.filter(|_| self.pointer.moved);
        let Some(v) = &mut self.viewer else { return };
        match l {
            Look::Close => v.shrink(),
            Look::Zoom(k) => v.zoom_at(k, None),
            Look::Fit if v.close_up() => v.zoom_at(0.0, at),
            Look::Fit => v.zoom_at((v.most() / 4.0).clamp(2.0, 4.0), at),
            Look::Page(n) => _ = v.turn_to((v.page as i32 + n).max(0) as usize, false),
            Look::Play => {
                v.playing = !v.playing && !v.cannot;
                if let Some(s) = &v.show {
                    // From the beginning, if it was seen to its end.
                    if v.playing && v.about.as_ref().is_some_and(|a| a.length > 0.0 && v.at >= a.length - 0.2) {
                        s.seek(0.0);
                    }
                    s.play(v.playing);
                }
            }
        }
    }

    /// Look at a file as large as there is room.
    pub fn look_at(&mut self, path: String) {
        if self.looks_closely() {
            return self.viewer_does(Look::Close);
        }
        self.view(path).enlarge();
    }

    pub(super) fn viewer_news(&mut self, id: u32, n: News) {
        if let Some(v) = self.viewer.as_mut().filter(|v| v.show.as_ref().is_some_and(|s| s.id == id)) {
            v.news(n);
            self.dirty = true;
        }
    }

    /// Tell it where the panel would draw it. Says whether the panel leaves
    /// that to the viewer, as somebody looks closely.
    pub fn view_beside(&mut self, path: &str, p: &Rc<Picture>, r: Rect) -> bool {
        let Some(v) = self.viewer.as_mut().filter(|v| v.path == path) else { return false };
        if v.side != r {
            v.side = r;
            if !v.large {
                let still = !v.grow.moving();
                v.aim(still);
            }
        }
        if v.page == 0 && !v.large && v.whole.as_ref().is_none_or(|w| w.w < p.w) {
            v.whole = Some(p.clone());
        }
        true
    }

    /// Move what is looked at, and have it sharp once it rests.
    pub(super) fn step_viewer(&mut self, dt: f32) -> bool {
        let Some(v) = &mut self.viewer else { return false };
        v.scale = self.scale;
        let moving = v.step(dt, self.animate);
        if v.is_done() {
            self.viewer = None;
            return false;
        }
        // What takes long waits until it rests.
        if v.quick || v.asked.0.is_none() || (!moving && v.grip.is_none()) {
            v.settle(&self.kit.work);
        }
        moving
    }
}
