//! Where things are in a PDF, and what is packed in them.

use super::lock::Lock;
use super::read::{Dict, Obj, Reader, is_space};
use super::unpack::{Filter, unpack};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

/// Where an object is: in the file, or in one of the packed pieces.
#[derive(Clone, Copy)]
struct Place {
    piece: Option<u32>,
    at: usize,
    /// How often it was written anew, which its lock goes by.
    turn: u32,
}

pub struct File<'a> {
    b: &'a [u8],
    places: HashMap<u32, Place>,
    /// Pieces that were unpacked last, by what they are.
    pieces: RefCell<VecDeque<(u32, Rc<Vec<u8>>)>>,
    lock: Option<Lock>,
    root: Option<u32>,
}

/// Something with data to it, as it is in the file.
pub struct Packed<'a> {
    pub dict: Dict,
    pub data: Cow<'a, [u8]>,
    pub filters: Vec<Filter>,
}

/// What unpacked pieces may take while they are kept.
const KEPT: usize = 2 << 20;

/// The most objects, and the most ways one after another to pack something.
const OBJECTS: usize = 2 << 20;
const WAYS: usize = 8;

/// What unpacked data may come to, all together for one of them.
pub(super) const LARGEST: usize = 24 << 20;

pub(super) fn find(b: &[u8], w: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    while let Some(n) = b.get(i..)?.iter().position(|c| *c == w[0]) {
        i += n;
        if b[i..].starts_with(w) {
            return Some(i);
        }
        i += 1;
    }
    None
}

impl<'a> File<'a> {
    /// None when it is locked with a password, or no longer wanted.
    pub fn open(b: &'a [u8], over: &dyn Fn() -> bool) -> Option<File<'a>> {
        let mut f = File { b, places: HashMap::new(), pieces: Default::default(), lock: None, root: None };
        let (mut i, mut packed, mut ends) = (0, Vec::new(), Vec::new());
        while let Some(at) = find(b, b"obj", i) {
            i = at + 3;
            if over() {
                return None;
            }
            if f.places.len() >= OBJECTS {
                break;
            }
            // "12 0 obj"
            let before = |mut e: usize| {
                while e > 0 && is_space(b[e - 1]) {
                    e -= 1;
                }
                let end = e;
                while e > 0 && end - e < 10 && b[e - 1].is_ascii_digit() {
                    e -= 1;
                }
                Some((e, std::str::from_utf8(&b[e..end]).ok()?.parse::<u32>().ok()?))
            };
            let Some((turn, id)) = before(at).filter(|g| g.0 < at).and_then(|g| Some((g.1, before(g.0)?.1))) else { continue };
            f.places.insert(id, Place { piece: None, at: i, turn });
            let mut r = Reader::at(b, i);
            r.skip();
            if b.get(r.at..r.at + 2) != Some(b"<<") {
                continue;
            }
            let Some(Obj::Dict(d)) = r.next(true, 0) else { continue };
            i = r.at;
            r.skip();
            if !b[r.at..].starts_with(b"stream") {
                continue;
            }
            // Past what is in it, which may look like anything.
            let long = d.get("Length").and_then(Obj::number).map_or(0, |n| n as usize);
            i = r.at + 6;
            if b.get(i.saturating_add(long)..).is_some_and(|b| b[..b.len().min(12)].windows(3).any(|w| w == b"end")) {
                i += long;
            } else if let Some(e) = find(b, b"endstream", i) {
                i = e + 9;
            }
            match d.get("Type").and_then(Obj::name) {
                Some("ObjStm") => packed.push(id),
                Some("XRef") => ends.push(d),
                _ => {}
            }
        }
        let mut i = 0;
        while let Some(at) = find(b, b"trailer", i) {
            i = at + 7;
            if over() {
                return None;
            }
            if let Some(Obj::Dict(d)) = Reader::at(b, i).next(true, 0) {
                ends.push(d);
            }
        }
        // Each time it was changed, these were written again at the end.
        for d in &ends {
            if let Some(Obj::Ref(id)) = d.get("Root") {
                f.root = Some(*id);
            }
        }
        if let Some(d) = ends.iter().rev().find(|d| d.get("Encrypt").is_some()) {
            let id = f.list(d.get("ID")).and_then(|v| if let Some(Obj::Text(t)) = v.first() { Some(t.clone()) } else { None });
            let not = if let Some(Obj::Ref(id)) = d.get("Encrypt") { *id } else { 0 };
            let how = f.dict(d.get("Encrypt")).map(|e| f.whole(e, 0, &mut 200))?;
            f.lock = Some(Lock::open(&how, &id.unwrap_or_default(), not)?);
        }
        // What is in pieces was often written later than what is not.
        let mut all = 0;
        for id in packed {
            let Some((d, data)) = f.stream(id) else { continue };
            all += data.len();
            if all > LARGEST * 3 || over() {
                break;
            }
            let count = f.number(d.get("N")).unwrap_or(0.0) as usize;
            let first = f.number(d.get("First")).unwrap_or(0.0) as usize;
            let mut r = Reader::new(&data);
            for _ in 0..count.min(OBJECTS.saturating_sub(f.places.len())) {
                let (Some(Obj::Number(one)), Some(Obj::Number(at))) = (r.next(false, 0), r.next(false, 0)) else { break };
                f.places.insert(one as u32, Place { piece: Some(id), at: first.saturating_add(at as usize), turn: 0 });
            }
            f.keep(id, data);
        }
        Some(f)
    }

    /// With what it refers to in place.
    fn whole(&self, mut d: Dict, deep: usize, left: &mut usize) -> Dict {
        d.0.truncate(*left);
        for (_, v) in d.0.iter_mut() {
            *left = left.saturating_sub(1);
            *v = match self.real(Some(v)) {
                Some(Obj::Dict(d)) if deep < 3 => Obj::Dict(self.whole(d, deep + 1, left)),
                Some(o) => o,
                None => Obj::Number(0.0),
            };
        }
        d
    }

    /// The object that all others hang on.
    pub fn root(&self) -> Option<Dict> {
        self.dict(self.root.map(Obj::Ref).as_ref()).or_else(|| {
            // The end of it is missing.
            self.places.keys().filter_map(|id| self.dict(Some(&Obj::Ref(*id)))).find(|d| d.get("Type").and_then(Obj::name) == Some("Catalog"))
        })
    }

    pub fn all(&self) -> impl Iterator<Item = u32> {
        self.places.keys().copied()
    }

    fn keep(&self, id: u32, data: Vec<u8>) -> Rc<Vec<u8>> {
        let (data, mut p) = (Rc::new(data), self.pieces.borrow_mut());
        p.push_front((id, data.clone()));
        while p.len() > 1 && p.iter().map(|p| p.1.len()).sum::<usize>() > KEPT {
            p.pop_back();
        }
        data
    }

    fn piece(&self, id: u32) -> Option<Rc<Vec<u8>>> {
        {
            let mut p = self.pieces.borrow_mut();
            if let Some(i) = p.iter().position(|p| p.0 == id) {
                let one = p.remove(i)?;
                p.push_front(one.clone());
                return Some(one.1);
            }
        }
        let data = self.stream(id)?.1;
        Some(self.keep(id, data))
    }

    fn object(&self, id: u32) -> Option<Obj> {
        let p = self.places.get(&id)?;
        if let Some(piece) = p.piece {
            // One that says it is in itself.
            if self.places.get(&piece)?.piece.is_some() {
                return None;
            }
            return Reader::at(&self.piece(piece)?, p.at).next(true, 0);
        }
        let mut o = Reader::at(self.b, p.at).next(true, 0)?;
        if let Some(l) = &self.lock {
            l.texts(&mut o, id, p.turn);
        }
        Some(o)
    }

    /// What a reference stands for.
    pub fn real(&self, o: Option<&Obj>) -> Option<Obj> {
        let mut o = o?.clone();
        for _ in 0..8 {
            let Obj::Ref(id) = o else { return Some(o) };
            o = self.object(id)?;
        }
        None
    }

    pub fn dict(&self, o: Option<&Obj>) -> Option<Dict> {
        if let Obj::Dict(d) = self.real(o)? { Some(d) } else { None }
    }

    pub fn number(&self, o: Option<&Obj>) -> Option<f32> {
        self.real(o)?.number()
    }

    pub fn list(&self, o: Option<&Obj>) -> Option<Vec<Obj>> {
        if let Obj::List(v) = self.real(o)? { Some(v) } else { None }
    }

    /// Numbers, such as those of a size.
    pub fn numbers(&self, o: Option<&Obj>) -> Option<Vec<f32>> {
        self.list(o)?.iter().map(|n| self.number(Some(n))).collect()
    }

    /// What is packed there, and how.
    pub fn packed(&self, id: u32) -> Option<Packed<'a>> {
        let p = self.places.get(&id).filter(|p| p.piece.is_none())?;
        let mut r = Reader::at(self.b, p.at);
        let Obj::Dict(mut dict) = r.next(true, 0)? else { return None };
        r.skip();
        if !self.b[r.at..].starts_with(b"stream") {
            return None;
        }
        let mut from = r.at + 6;
        from += (self.b.get(from) == Some(&b'\r')) as usize;
        from += (self.b.get(from) == Some(&b'\n')) as usize;
        let ends = |e: usize| self.b.get(e..).is_some_and(|b| b[..b.len().min(12)].windows(3).any(|w| w == b"end"));
        let end = self
            .number(dict.get("Length"))
            .and_then(|n| from.checked_add(n as usize))
            .filter(|e| ends(*e))
            .or_else(|| find(self.b, b"endstream", from))
            .unwrap_or(self.b.len());
        let mut data = Cow::Borrowed(self.b.get(from..end)?);
        let filters = self.filters(&dict);
        if let Some(l) = &self.lock
            && dict.get("Type").and_then(Obj::name) != Some("XRef")
            && !filters.iter().any(|f| f.name == "Crypt")
        {
            data = Cow::Owned(l.data(&data, id, p.turn));
            dict.0.iter_mut().for_each(|v| l.texts(&mut v.1, id, p.turn));
        }
        Some(Packed { dict, data, filters })
    }

    pub fn filters(&self, d: &Dict) -> Vec<Filter> {
        let many = |a: &str, b: &str| match self.real(d.get(a).or(d.get(b))) {
            Some(Obj::List(v)) => v.iter().take(WAYS).map(|o| self.real(Some(o)).unwrap_or(Obj::Number(0.0))).collect(),
            Some(o) => vec![o],
            None => Vec::new(),
        };
        let with = many("DecodeParms", "DP");
        let one = |(i, o): (usize, &Obj)| {
            let mut with = if let Some(Obj::Dict(d)) = with.get(i) { d.clone() } else { Dict::default() };
            // One of them is itself something packed.
            for v in with.0.iter_mut().filter(|v| v.0 != "JBIG2Globals") {
                v.1 = self.real(Some(&v.1)).unwrap_or(Obj::Number(0.0));
            }
            Some(Filter { name: o.name()?.into(), with })
        };
        many("Filter", "F").iter().enumerate().filter_map(one).collect()
    }

    /// What is packed there, unpacked. None for pictures.
    pub fn stream(&self, id: u32) -> Option<(Dict, Vec<u8>)> {
        let p = self.packed(id)?;
        let (data, left) = unpack(p.data, &p.filters, LARGEST);
        left.is_none().then(|| (p.dict, data.into_owned()))
    }
}
