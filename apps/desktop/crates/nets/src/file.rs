//! Reading a network from its file. ONNX files are in the format of protocol
//! buffers: fields with a number, one after the other, in any order.

use crate::table::Table;

/// A field: a number, or bytes, which may be fields again.
enum Field<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

impl<'a> Field<'a> {
    fn bytes(&self) -> &'a [u8] {
        if let Field::Bytes(b) = self { b } else { &[] }
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(self.bytes()).into_owned()
    }

    fn whole(&self) -> i64 {
        if let Field::Number(n) = self { *n as i64 } else { 0 }
    }

    fn float(&self) -> f32 {
        if let Field::Bytes(b) = self { four(b) } else { 0.0 }
    }
}

fn four(b: &[u8]) -> f32 {
    b.first_chunk::<4>().map_or(0.0, |b| f32::from_le_bytes(*b))
}

/// The fields of a message with their numbers. Ends at the first thing that is
/// not one.
struct Fields<'a>(&'a [u8]);

fn number(b: &mut &[u8]) -> Option<u64> {
    let mut v = 0u64;
    for i in 0..10 {
        let (first, rest) = b.split_first()?;
        *b = rest;
        v |= u64::from(first & 127) << (7 * i).min(63);
        if first & 128 == 0 {
            return Some(v);
        }
    }
    None
}

impl<'a> Iterator for Fields<'a> {
    type Item = (u64, Field<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        let key = number(&mut self.0)?;
        let n = match key & 7 {
            0 => return Some((key >> 3, Field::Number(number(&mut self.0)?))),
            1 => 8,
            2 => number(&mut self.0)? as usize,
            5 => 4,
            _ => return None,
        };
        let (b, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some((key >> 3, Field::Bytes(b)))
    }
}

/// Numbers that are repeated: each in a field of its own, or many in one.
fn wholes(f: &Field, to: &mut Vec<i64>) {
    match f {
        Field::Number(n) => to.push(*n as i64),
        Field::Bytes(b) => {
            let mut b = *b;
            to.extend(std::iter::from_fn(|| number(&mut b)).map(|n| n as i64));
        }
    }
}

fn floats(f: &Field, to: &mut Vec<f32>) {
    to.extend(f.bytes().as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
}

/// What a step was given besides its tables.
#[derive(Default)]
pub struct Extra {
    name: String,
    float: f32,
    whole: i64,
    text: String,
    table: Option<Table>,
    wholes: Vec<i64>,
}

#[derive(Default)]
pub struct Step {
    pub kind: String,
    pub takes: Vec<String>,
    pub gives: Vec<String>,
    extras: Vec<Extra>,
}

impl Step {
    fn extra(&self, name: &str) -> Option<&Extra> {
        self.extras.iter().find(|e| e.name == name)
    }

    pub fn float(&self, name: &str, or: f32) -> f32 {
        self.extra(name).map_or(or, |e| e.float)
    }

    pub fn whole(&self, name: &str, or: i64) -> i64 {
        self.extra(name).map_or(or, |e| e.whole)
    }

    pub fn text(&self, name: &str) -> &str {
        self.extra(name).map_or("", |e| &e.text)
    }

    pub fn wholes(&self, name: &str) -> Option<&[i64]> {
        self.extra(name).map(|e| &e.wholes[..])
    }

    pub fn table(&mut self, name: &str) -> Option<Table> {
        self.extras.iter_mut().find(|e| e.name == name)?.table.take()
    }
}

#[derive(Default)]
pub struct File {
    pub steps: Vec<Step>,
    pub fixed: Vec<(String, Table)>,
    pub takes: Vec<String>,
    pub gives: Vec<String>,
}

pub fn read(b: &[u8]) -> Result<File, String> {
    let mut out = File::default();
    let graph = Fields(b).find(|f| f.0 == 7).ok_or("This is not a network")?.1;
    for (n, f) in Fields(graph.bytes()) {
        match n {
            1 => out.steps.push(step(f.bytes())?),
            5 => out.fixed.push(table(f.bytes())?),
            11 => out.takes.push(name(f.bytes())),
            12 => out.gives.push(name(f.bytes())),
            _ => {}
        }
    }
    // Old files name the fixed ones as something that is given, too.
    out.takes.retain(|t| !out.fixed.iter().any(|f| f.0 == *t));
    Ok(out)
}

fn name(b: &[u8]) -> String {
    Fields(b).find(|f| f.0 == 1).map(|f| f.1.text()).unwrap_or_default()
}

fn step(b: &[u8]) -> Result<Step, String> {
    let mut s = Step::default();
    for (n, f) in Fields(b) {
        match n {
            1 => s.takes.push(f.text()),
            2 => s.gives.push(f.text()),
            4 => s.kind = f.text(),
            5 => {
                let mut e = Extra::default();
                for (n, f) in Fields(f.bytes()) {
                    match n {
                        1 => e.name = f.text(),
                        2 => e.float = f.float(),
                        3 => e.whole = f.whole(),
                        4 => e.text = f.text(),
                        5 => e.table = Some(table(f.bytes())?.1),
                        8 => wholes(&f, &mut e.wholes),
                        _ => {}
                    }
                }
                s.extras.push(e);
            }
            _ => {}
        }
    }
    Ok(s)
}

fn table(b: &[u8]) -> Result<(String, Table), String> {
    let (mut dims, mut kind, mut name, mut raw) = (Vec::new(), 0, String::new(), &[][..]);
    let (mut fl, mut wh) = (Vec::new(), Vec::new());
    for (n, f) in Fields(b) {
        match n {
            1 => wholes(&f, &mut dims),
            2 => kind = f.whole(),
            4 => floats(&f, &mut fl),
            5 | 7 => wholes(&f, &mut wh),
            8 => name = f.text(),
            9 => raw = f.bytes(),
            _ => {}
        }
    }
    let dims: Vec<usize> = dims.into_iter().map(|d| d.max(0) as usize).collect();
    let count = dims.iter().try_fold(1usize, |a, d| a.checked_mul(*d)).unwrap_or(usize::MAX);
    match kind {
        1 => fl.extend(raw.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b))),
        6 => wh.extend(raw.as_chunks::<4>().0.iter().map(|b| i64::from(i32::from_le_bytes(*b)))),
        7 => wh.extend(raw.as_chunks::<8>().0.iter().map(|b| i64::from_le_bytes(*b))),
        k => return Err(format!("It has numbers of a kind that is not known ({k})")),
    }
    if count != if kind == 1 { fl.len() } else { wh.len() } {
        return Err("Some of its numbers are missing".into());
    }
    Ok((name, if kind == 1 { Table::new(&dims, fl) } else { Table::whole(&dims, wh) }))
}
