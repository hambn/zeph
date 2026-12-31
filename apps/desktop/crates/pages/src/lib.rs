//! Pages of PDF files, drawn as pictures. Everything about how a file is put
//! together is in the engine, and how lines and letters are filled in paint.

mod ccitt;
mod color;
mod face;
mod func;
mod image;
mod jbig2;
mod jpx;
mod layer;
mod library;
mod mq;
mod page;
mod room;
mod shade;
#[cfg(test)]
mod tests;

use color::Space;
use engine::files::pdf::{Dict, File, Obj};
use face::Face;
use layer::{Area, Layer};
use library::Library;
use paint::Picture;
use paint::path::Matrix;
use paint::shrink::Ask;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// What the names in a page stand for.
pub(crate) struct With {
    all: Dict,
    parts: RefCell<HashMap<&'static str, Rc<Dict>>>,
    spaces: RefCell<HashMap<String, Option<Rc<Space>>>>,
}

impl With {
    fn new(all: Dict) -> With {
        With { all, parts: Default::default(), spaces: Default::default() }
    }

    fn get(&self, f: &File, part: &'static str, name: &str) -> Option<Obj> {
        let d = self.parts.borrow_mut().entry(part).or_insert_with(|| Rc::new(f.dict(self.all.get(part)).unwrap_or_default())).clone();
        d.get(name).cloned()
    }

    fn space(&self, f: &File, o: Option<&Obj>) -> Option<Rc<Space>> {
        let Some(Obj::Name(n)) = o else { return Space::read(f, o, &self.all, 0) };
        if let Some(s) = self.spaces.borrow().get(n) {
            return s.clone();
        }
        let s = Space::read(f, o, &self.all, 0);
        self.spaces.borrow_mut().insert(n.clone(), s.clone());
        s
    }
}

/// The most pixels that a page is drawn with.
const LARGEST: usize = 16 << 20;
/// What the fonts that are kept may take together.
const FACES: usize = 4 << 20;

type OneFace = Rc<RefCell<Face>>;

pub struct Doc<'a> {
    file: File<'a>,
    pages: Vec<u32>,
    library: Library,
    faces: RefCell<Vec<(u32, OneFace)>>,
    /// Parts that are there but not shown.
    hidden: HashSet<u32>,
}

impl<'a> Doc<'a> {
    /// None when it needs a password, has no pages, or is no longer wanted.
    pub fn open(b: &'a [u8], over: &dyn Fn() -> bool) -> Option<Doc<'a>> {
        let file = File::open(b, over)?;
        let mut d = Doc { file, pages: Vec::new(), library: Library::default(), faces: Default::default(), hidden: HashSet::new() };
        let f = &d.file;
        let root = f.root().unwrap_or_default();
        let kind = |d: &Dict| f.real(d.get("Type")).and_then(|t| t.name().map(String::from)).unwrap_or_default();
        // In their order, each branch once.
        let (mut todo, mut seen) = (Vec::from_iter(root.get("Pages").cloned()), HashSet::new());
        while let Some(o) = todo.pop() {
            let Obj::Ref(id) = o else { continue };
            if !seen.insert(id) || seen.len() > 200_000 || over() {
                continue;
            }
            let Some(p) = f.dict(Some(&o)) else { continue };
            match f.list(p.get("Kids")) {
                Some(k) if kind(&p) != "Page" && todo.len() < 1 << 20 => todo.extend(k.into_iter().rev()),
                _ => d.pages.push(id),
            }
        }
        if d.pages.is_empty() {
            d.pages = f.all().filter(|id| f.dict(Some(&Obj::Ref(*id))).is_some_and(|d| kind(&d) == "Page")).collect();
            d.pages.sort();
        }
        if let Some(o) = f.dict(root.get("OCProperties")) {
            let how = f.dict(o.get("D")).unwrap_or_default();
            let ids = |v: Option<Vec<Obj>>| v.unwrap_or_default().into_iter().filter_map(|o| if let Obj::Ref(id) = o { Some(id) } else { None });
            if f.real(how.get("BaseState")).as_ref().and_then(Obj::name) == Some("OFF") {
                d.hidden.extend(ids(f.list(o.get("OCGs"))));
                ids(f.list(how.get("ON"))).for_each(|id| {
                    d.hidden.remove(&id);
                });
            }
            d.hidden.extend(ids(f.list(how.get("OFF"))));
        }
        (!d.pages.is_empty() && !over()).then_some(d)
    }

    pub fn pages(&self) -> usize {
        self.pages.len()
    }

    /// Something of a page, or of what it is in.
    fn of(&self, page: &Dict, key: &str) -> Option<Obj> {
        let mut d = page.clone();
        for _ in 0..40 {
            if let Some(o) = d.get(key).filter(|o| self.file.real(Some(o)).is_some()) {
                return Some(o.clone());
            }
            d = self.file.dict(d.get("Parent"))?;
        }
        None
    }

    /// What is seen of a page, how it is turned, and how large its units are.
    fn frame(&self, page: &Dict) -> ([f32; 4], i32, f32) {
        let rect = |k: &str| {
            let v = self.file.numbers(self.of(page, k).as_ref())?;
            let r = [v.first()?.min(*v.get(2)?), v[1].min(*v.get(3)?), v[0].max(v[2]), v[1].max(v[3])];
            (r[2] - r[0] >= 1.0 && r[3] - r[1] >= 1.0 && r.iter().all(|v| v.abs() < 1e6)).then_some(r)
        };
        let media = rect("MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
        let r = rect("CropBox")
            .map(|c| [c[0].max(media[0]), c[1].max(media[1]), c[2].min(media[2]), c[3].min(media[3])])
            .filter(|c| c[2] - c[0] >= 1.0 && c[3] - c[1] >= 1.0)
            .unwrap_or(media);
        let turn = self.file.number(self.of(page, "Rotate").as_ref()).map_or(0, |n| (n as i32 / 90).rem_euclid(4));
        (r, turn, self.file.number(page.get("UserUnit")).filter(|u| *u > 0.0 && *u < 1000.0).unwrap_or(1.0))
    }

    /// The size of a page in points, of which an inch has 72.
    pub fn size(&self, i: usize) -> Option<(f32, f32)> {
        let (r, turn, unit) = self.frame(&self.file.dict(Some(&Obj::Ref(*self.pages.get(i)?)))?);
        let (w, h) = ((r[2] - r[0]) * unit, (r[3] - r[1]) * unit);
        Some(if turn % 2 == 1 { (h, w) } else { (w, h) })
    }

    /// A page as large as it is asked for, or a part of it. One that takes too
    /// long is shown as far as it came. None when it is no longer wanted.
    pub fn draw(&self, i: usize, ask: &Ask, over: &dyn Fn() -> bool) -> Option<Picture> {
        let d = self.file.dict(Some(&Obj::Ref(*self.pages.get(i)?)))?;
        let (r, turn, _) = self.frame(&d);
        let (w, h) = if turn % 2 == 1 { (r[3] - r[1], r[2] - r[0]) } else { (r[2] - r[0], r[3] - r[1]) };
        let (ow, oh, part) = match ask.part {
            Some(p) => (ask.w.max(1), ask.h.max(1), p),
            None => {
                let k = (ask.w as f32 / w).min(ask.h as f32 / h);
                (((w * k).round() as usize).max(1), ((h * k).round() as usize).max(1), [0.0, 0.0, 1.0, 1.0])
            }
        };
        if ow.checked_mul(oh).is_none_or(|n| n > LARGEST) || part[2] <= part[0] || part[3] <= part[1] {
            return None;
        }
        // Upright first, with the first row at the top.
        let up = match turn {
            0 => [1.0, 0.0, 0.0, -1.0, -r[0], r[3]],
            1 => [0.0, 1.0, 1.0, 0.0, -r[1], -r[0]],
            2 => [-1.0, 0.0, 0.0, 1.0, r[2], -r[1]],
            _ => [0.0, -1.0, -1.0, 0.0, r[3], r[2]],
        };
        let (kx, ky) = (ow as f32 / ((part[2] - part[0]) * w), oh as f32 / ((part[3] - part[1]) * h));
        let m = Matrix([kx, 0.0, 0.0, ky, -part[0] * w * kx, -part[1] * h * ky]).then(&Matrix(up));
        let area = Area { x0: 0, y0: 0, x1: ow as i32, y1: oh as i32 };
        let late = room::late();
        let l = page::draw(self, &d, m, Layer::new(&area, 0xffff_ffff)?, &|| over() || late())?;
        (!over()).then_some(Picture { w: l.w, h: l.h, px: l.px })
    }

    fn face(&self, id: u32, d: &Dict) -> OneFace {
        let mut v = self.faces.borrow_mut();
        if let Some(i) = v.iter().position(|f| f.0 == id && id > 0) {
            let one = v.remove(i);
            v.insert(0, one);
            return v[0].1.clone();
        }
        let face = Rc::new(RefCell::new(Face::read(&self.file, d, &self.library)));
        if id > 0 {
            v.insert(0, (id, face.clone()));
            while v.len() > 1 && v.iter().map(|f| f.1.try_borrow().map_or(0, |f| f.bytes())).sum::<usize>() > FACES {
                v.pop();
            }
        }
        face
    }
}
