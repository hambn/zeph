//! Who wrote a PDF and what it is called, without reading all of it: its end
//! tells where the tables are, and those where each object is.

use super::file::File;
use super::read::{Dict, Obj, Reader, is_space};
use sys::inflate::zlib;

/// Reads so many bytes from there on, or fewer.
type Read<'a> = &'a mut dyn FnMut(u64, usize) -> Vec<u8>;

const STEP: usize = 16 << 10;
const LARGEST: usize = 8 << 20;
/// One that is broken is read as a whole when it is not larger than this.
const SMALL: u64 = 1 << 20;
/// A file that was changed often has a table for each time.
const TABLES: usize = 40;

/// What it says about itself, by name. None when it is locked.
pub fn info(read: Read, len: u64) -> Option<Vec<(String, Vec<u8>)>> {
    let d = by_tables(read, len).or_else(|| {
        let all = Some(read(0, SMALL as usize)).filter(|_| len <= SMALL)?;
        let f = File::open(&all, &|| false)?;
        // Without a table, the one that looks like it.
        let is = |d: &Dict| d.get("Producer").or(d.get("Creator")).or(d.get("CreationDate")).is_some() && d.get("Type").is_none();
        let locked = all.windows(9).any(|w| w == b"/Encrypt ");
        let mut d = f.all().filter_map(|id| f.dict(Some(&Obj::Ref(id)))).find(|d| is(d) && !locked)?;
        d.0.iter_mut().for_each(|v| v.1 = f.real(Some(&v.1)).unwrap_or(Obj::Number(0.0)));
        Some(d)
    })?;
    Some(d.0.into_iter().filter_map(|(k, v)| if let Obj::Text(t) = v { Some((k, t)) } else { None }).collect())
}

/// Where objects are, as one table tells.
enum Table {
    /// Lines of twenty letters: from which number on, how many, and where.
    Lines(Vec<(u64, u64, u64)>),
    /// Numbers of so many bytes, for these objects.
    Packed([usize; 3], Vec<(u64, u64)>, Vec<u8>),
}

enum Place {
    At(u64),
    /// In another object, together with others.
    In(u64),
}

fn by_tables(read: Read, len: u64) -> Option<Dict> {
    let tail = read(len.saturating_sub(2048), 2048);
    let i = tail.windows(9).rposition(|w| w == b"startxref")?;
    let mut at = Reader::at(&tail, i + 9).next(false, 0)?.whole()?;
    let (mut tables, mut info) = (Vec::new(), None);
    for _ in 0..TABLES {
        let (t, d) = table(read, at)?;
        if d.get("Encrypt").is_some() {
            return Some(Dict::default());
        }
        tables.push(t);
        info = info.or(d.get("Info").cloned());
        // The numbers of old programs, and beside them those of new ones.
        if let Some(more) = d.get("XRefStm").and_then(Obj::whole) {
            tables.extend(table(read, more).map(|t| t.0));
        }
        match d.get("Prev").and_then(Obj::whole).filter(|p| *p != at) {
            Some(p) => at = p,
            None => break,
        }
    }
    let mut d = match object(read, &tables, info)? {
        Obj::Dict(d) => d,
        _ => return None,
    };
    for v in d.0.iter_mut().filter(|v| matches!(v.1, Obj::Ref(_))) {
        v.1 = object(read, &tables, Some(v.1.clone())).unwrap_or(Obj::Number(0.0));
    }
    Some(d)
}

fn table(read: Read, at: u64) -> Option<(Table, Dict)> {
    let b = read(at, 64);
    let gap = b.iter().take_while(|c| is_space(**c)).count();
    if !b[gap..].starts_with(b"xref") {
        let (Obj::Dict(d), Some(data)) = thing(read, at)? else { return None };
        let numbers = |k: &str| if let Some(Obj::List(v)) = d.get(k) { v.iter().map(Obj::whole).collect::<Option<Vec<u64>>>() } else { None };
        let w = numbers("W")?;
        let sizes = [0, 1, 2].map(|i| w.get(i).copied().unwrap_or(0).min(9) as usize);
        let index = numbers("Index").unwrap_or_else(|| vec![0, d.get("Size").and_then(Obj::whole).unwrap_or(0)]);
        return Some((Table::Packed(sizes, index.chunks_exact(2).map(|c| (c[0], c[1])).collect(), data), d));
    }
    let (mut at, mut lines) = (at + gap as u64 + 4, Vec::new());
    for _ in 0..2000 {
        let b = read(at, STEP);
        let mut r = Reader::at(&b, 0);
        match r.next(true, 0)? {
            Obj::Number(from) => {
                let count = r.next(false, 0)?.whole()?;
                r.skip();
                let start = at + r.at as u64;
                lines.push((from as u64, count, start));
                at = start.checked_add(count.checked_mul(20)?)?;
            }
            Obj::Word(w) if w == "trailer" => {
                let Obj::Dict(d) = r.next(true, 0)? else { return None };
                return Some((Table::Lines(lines), d));
            }
            _ => return None,
        }
    }
    None
}

fn place(read: Read, tables: &[Table], id: u64) -> Option<Place> {
    for t in tables {
        match t {
            Table::Lines(v) => {
                let Some((from, _, at)) = v.iter().find(|l| id >= l.0 && id - l.0 < l.1) else { continue };
                let b = read(at + (id - from) * 20, 20);
                let mut r = Reader::at(&b, 0);
                let at = r.next(false, 0)?.whole()?;
                r.next(false, 0)?;
                // One that is free may be in the table of new programs.
                if r.next(false, 0)? == Obj::Word("n".into()) {
                    return Some(Place::At(at));
                }
            }
            Table::Packed(w, index, data) => {
                let mut before = 0u64;
                for (from, count) in index {
                    if id < *from || id - from >= *count {
                        before = before.saturating_add(*count);
                        continue;
                    }
                    let line = w.iter().sum::<usize>();
                    let at = usize::try_from(before.checked_add(id - from)?.checked_mul(line as u64)?).ok()?;
                    let b = data.get(at..at.checked_add(line)?)?;
                    let number = |b: &[u8]| b.iter().fold(0u64, |n, c| n << 8 | *c as u64);
                    let sort = if w[0] == 0 { 1 } else { number(&b[..w[0]]) };
                    let n = number(&b[w[0]..w[0] + w[1]]);
                    return match sort {
                        1 => Some(Place::At(n)),
                        2 => Some(Place::In(n)),
                        _ => None,
                    };
                }
            }
        }
    }
    None
}

fn object(read: Read, tables: &[Table], o: Option<Obj>) -> Option<Obj> {
    let id = match o? {
        Obj::Ref(id) => id as u64,
        o => return Some(o),
    };
    let within = match place(read, tables, id)? {
        Place::At(at) => return thing(read, at).map(|t| t.0),
        Place::In(within) => within,
    };
    let Place::At(at) = place(read, tables, within)? else { return None };
    let (Obj::Dict(d), Some(data)) = thing(read, at)? else { return None };
    let first = d.get("First")?.whole()?;
    let mut r = Reader::at(&data, 0);
    for _ in 0..d.get("N")?.whole()? {
        let (n, at) = (r.next(false, 0)?.whole()?, r.next(false, 0)?.whole()?);
        if n == id {
            return Reader::at(&data, usize::try_from(first.checked_add(at)?).ok()?).next(true, 0);
        }
    }
    None
}

/// The object that is there, and what it holds besides.
fn thing(read: Read, at: u64) -> Option<(Obj, Option<Vec<u8>>)> {
    let b = read(at, STEP);
    let mut r = Reader::at(&b, 0);
    // "12 0 obj"
    r.next(false, 0)?.whole()?;
    r.next(false, 0)?.whole()?;
    if r.next(false, 0)? != Obj::Word("obj".into()) {
        return None;
    }
    let o = r.next(true, 0)?;
    r.skip();
    let Obj::Dict(d) = &o else { return Some((o, None)) };
    if !b[r.at.min(b.len())..].starts_with(b"stream") {
        return Some((o, None));
    }
    let mut from = r.at + 6;
    from += (b.get(from) == Some(&b'\r')) as usize;
    from += (b.get(from) == Some(&b'\n')) as usize;
    let len = usize::try_from(d.get("Length")?.whole()?).ok()?;
    let data = read(at + from as u64, len);
    if data.len() != len {
        return None;
    }
    let one = |o: Option<&Obj>| if let Some(Obj::List(v)) = o { v.first().cloned() } else { o.cloned() };
    let data = match one(d.get("Filter")) {
        None => data,
        Some(Obj::Name(n)) if n == "FlateDecode" => zlib(&data, LARGEST)?,
        _ => return None,
    };
    let data = match one(d.get("DecodeParms")) {
        Some(Obj::Dict(p)) if p.get("Predictor").and_then(Obj::whole).is_some_and(|p| p > 9) => {
            whole_lines(&data, p.get("Columns").and_then(Obj::whole).unwrap_or(1).clamp(1, 100) as usize)?
        }
        _ => data,
    };
    Some((o, Some(data)))
}

/// Lines were written as what differs from the one above, which packs better.
fn whole_lines(b: &[u8], long: usize) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    for l in b.chunks_exact(long + 1) {
        let above = out.len().checked_sub(long);
        for (i, c) in l[1..].iter().enumerate() {
            let up = above.map_or(0, |a| out[a + i]);
            let left = if i > 0 { out[out.len() - 1] } else { 0 };
            out.push(c.wrapping_add(match l[0] {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((left as u16 + up as u16) / 2) as u8,
                _ => return None,
            }));
        }
    }
    Some(out)
}
