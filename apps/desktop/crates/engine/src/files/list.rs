//! How a list of files is kept.
//!
//! One part per folder: a line with the length of what follows, when the
//! folder last changed and its path (">12 18a3f /home/ada"), then a line per
//! thing in it. "d name" is a folder and "f name" a file; capital letters stand
//! for what file managers hide. A name with letters beyond ASCII is followed by
//! its plain form, so that looking for bytes finds it.
//!
//! Parts are written in blocks, each of them packed, and where those begin is
//! at the very end. So a search reads one block after the other, on several
//! threads, and never holds the whole list.

use crate::{dirs, room, search};
use std::collections::HashSet;
use std::fs::File;
use std::hash::{BuildHasherDefault, Hasher};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use sys::pack::{pack, unpack};

const BLOCK: usize = 128 * 1024;
const MAGIC: &[u8; 8] = b"zephls02";
/// Between a name and its plain form.
const PLAIN: u8 = 0;

pub fn path(base: &Path, list: &str) -> PathBuf {
    base.join(format!("{list}.list"))
}

/// Where what changed since is.
pub fn news_path(base: &Path, list: &str) -> PathBuf {
    base.join(format!("{list}.news"))
}

// ---- parts -------------------------------------------------------------------

/// What a part says about its folder.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sort {
    Plain,
    /// Listed for itself, not because the folder above it is.
    Top,
    /// Neither this folder nor what was in it is there any more.
    Gone,
    /// It says itself that programs fill it, so it is in the other list.
    Other,
}

#[derive(Clone, Copy)]
pub struct Part<'a> {
    pub sort: Sort,
    pub dir: &'a str,
    /// When the folder changed, or one of the two below.
    pub time: u64,
    pub names: &'a [u8],
}

/// Nothing is known about when it changed.
pub const UNKNOWN: u64 = 0;
/// It was changing just as it was read, so it has to be read again.
pub const AGAIN: u64 = 1;

pub struct Parts<'a> {
    text: &'a [u8],
    at: usize,
}

pub fn parts(text: &[u8]) -> Parts<'_> {
    Parts { text, at: 0 }
}

impl<'a> Iterator for Parts<'a> {
    type Item = Part<'a>;
    fn next(&mut self) -> Option<Part<'a>> {
        let b = self.text.get(self.at..)?;
        let sort = match b.first()? {
            b'>' => Sort::Plain,
            b'+' => Sort::Top,
            b'-' => Sort::Gone,
            b'~' => Sort::Other,
            _ => return None,
        };
        let mut i = 1;
        let mut number = |base: u64| {
            let mut n = 0u64;
            while let Some(d) = b.get(i).and_then(|c| (*c as char).to_digit(16)) {
                n = n.wrapping_mul(base).wrapping_add(d as u64);
                i += 1;
            }
            i += 1;
            n
        };
        let (len, time) = (number(16) as usize, number(16));
        let end = i + b.get(i..)?.iter().position(|c| *c == b'\n')?;
        let dir = std::str::from_utf8(&b[i..end]).ok()?;
        let names = b.get(end + 1..(end + 1).checked_add(len)?)?;
        self.at += end + 1 + len;
        Some(Part { sort, dir, time, names })
    }
}

pub fn put(out: &mut Vec<u8>, p: &Part) {
    let sort = match p.sort {
        Sort::Plain => '>',
        Sort::Top => '+',
        Sort::Gone => '-',
        Sort::Other => '~',
    };
    let _ = writeln!(out, "{sort}{:x} {:x} {}", p.names.len(), p.time, p.dir);
    out.extend_from_slice(p.names);
}

/// One line of a part.
#[derive(Clone, Copy)]
pub struct Line<'a> {
    pub dir: bool,
    pub hidden: bool,
    pub name: &'a [u8],
    /// In small letters without accents, where that is more than changing case.
    pub plain: Option<&'a [u8]>,
}

impl<'a> Line<'a> {
    /// From a line without its end.
    pub fn of(l: &'a [u8]) -> Option<Line<'a>> {
        let (sort, name) = (*l.first()?, l.get(2..)?);
        let (name, plain) = match name.iter().position(|c| *c == PLAIN) {
            Some(i) => (&name[..i], Some(&name[i + 1..])),
            None => (name, None),
        };
        Some(Line { dir: sort | 32 == b'd', hidden: sort & 32 == 0, name, plain })
    }
}

pub fn lines(names: &[u8]) -> impl Iterator<Item = Line<'_>> {
    names.split(|c| *c == b'\n').filter_map(Line::of)
}

pub fn put_line(out: &mut Vec<u8>, name: &str, dir: bool, hidden: bool) {
    let sort = if dir { b'd' } else { b'f' };
    out.extend([if hidden { sort & !32 } else { sort }, b' ']);
    out.extend(name.as_bytes());
    if !name.is_ascii() {
        out.push(PLAIN);
        out.extend(search::fold(name).into_bytes());
    }
    out.push(b'\n');
}

// ---- files of them -----------------------------------------------------------

/// Writes a list under another name until it is whole.
pub struct Out {
    file: File,
    tmp: PathBuf,
    at: u64,
    starts: Vec<u64>,
    part: Vec<u8>,
    packed: Vec<u8>,
    /// How much room there is for it on the drive.
    most: u64,
    /// How long it is unpacked.
    size: u64,
}

impl Out {
    pub fn new(base: &Path, name: &str) -> io::Result<Out> {
        let tmp = base.join(format!("{name}.part{}", std::process::id()));
        Ok(Out { file: dirs::private_file(&tmp)?, tmp, at: 0, starts: Vec::new(), part: Vec::new(), packed: Vec::new(), most: room::list(base, name), size: 0 })
    }

    #[cfg(test)]
    pub fn most(mut self, most: u64) -> Out {
        self.most = most;
        self
    }

    /// Whole parts, read together from then on. Left out when there is no room.
    pub fn block(&mut self, b: &[u8]) -> io::Result<()> {
        if !b.is_empty() {
            self.packed.clear();
            self.packed.extend((b.len() as u32).to_le_bytes());
            pack(b, &mut self.packed);
            if self.at + self.packed.len() as u64 > self.most {
                return Ok(());
            }
            self.size += b.len() as u64;
            self.starts.push(self.at);
            self.file.write_all(&self.packed)?;
            self.at += self.packed.len() as u64;
        }
        Ok(())
    }

    pub fn put(&mut self, p: &Part) -> io::Result<()> {
        put(&mut self.part, p);
        if self.part.len() < BLOCK { Ok(()) } else { self.flush() }
    }

    fn flush(&mut self) -> io::Result<()> {
        let b = std::mem::take(&mut self.part);
        self.block(&b)?;
        self.part = b;
        self.part.clear();
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.at == 0 && self.part.is_empty()
    }

    /// How long it is by now, unpacked.
    pub fn size(&self) -> u64 {
        self.size + self.part.len() as u64
    }

    /// Whether nothing more is to be looked for: what is left of the room is
    /// for what comes later.
    pub fn is_full(&self) -> bool {
        self.at >= self.most / 16 * 15
    }

    /// The list is whole, and takes this place.
    pub fn finish(mut self, to: &Path) -> io::Result<()> {
        self.flush()?;
        self.starts.push(self.at);
        let mut end: Vec<u8> = self.starts.iter().flat_map(|s| s.to_le_bytes()).collect();
        end.extend((self.starts.len() as u64).to_le_bytes());
        end.extend(MAGIC);
        self.file.write_all(&end)?;
        std::fs::rename(&self.tmp, to)
    }
}

impl Drop for Out {
    fn drop(&mut self) {
        // Nothing is there any more once it was finished.
        let _ = std::fs::remove_file(&self.tmp);
    }
}

/// What a thread collects before it hands over a block.
pub fn full(b: &[u8]) -> bool {
    b.len() >= BLOCK
}

/// Where a block is read to.
#[derive(Default)]
pub struct Room {
    packed: Vec<u8>,
    text: Vec<u8>,
}

pub struct List {
    file: File,
    /// Where each block begins, and where the last one ends.
    starts: Vec<u64>,
}

impl List {
    pub fn open(path: &Path) -> io::Result<List> {
        let bad = || io::Error::from(io::ErrorKind::InvalidData);
        let mut file = File::open(path)?;
        let len = file.seek(SeekFrom::End(0))?;
        let mut end = [0; 16];
        file.seek(SeekFrom::Start(len.checked_sub(16).ok_or_else(bad)?))?;
        file.read_exact(&mut end)?;
        let count = u64::from_le_bytes(end[..8].try_into().unwrap());
        if &end[8..] != MAGIC || count == 0 || count > len / 8 {
            return Err(bad());
        }
        let table = len.checked_sub(16 + count * 8).ok_or_else(bad)?;
        file.seek(SeekFrom::Start(table))?;
        let mut all = vec![0; count as usize * 8];
        file.read_exact(&mut all)?;
        let starts: Vec<u64> = all.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
        let whole = starts.first() == Some(&0) && starts.last() == Some(&table) && starts.is_sorted();
        if whole { Ok(List { file, starts }) } else { Err(bad()) }
    }

    /// Whether some were left out because there was no room.
    pub fn is_full(&self, base: &Path, name: &str) -> bool {
        self.starts.last().is_some_and(|s| *s >= room::list(base, name) / 16 * 15)
    }

    pub fn blocks(&self) -> usize {
        self.starts.len() - 1
    }

    /// Read a block. The room is used again; any thread may ask.
    pub fn read<'a>(&self, block: usize, room: &'a mut Room) -> io::Result<&'a [u8]> {
        let (from, end) = (self.starts[block], self.starts[block + 1]);
        let Room { packed, text } = room;
        packed.resize((end - from) as usize, 0);
        self.read_at(from, packed)?;
        let whole = packed.split_first_chunk::<4>().is_some_and(|(len, d)| {
            let len = u32::from_le_bytes(*len) as usize;
            // No byte stands for more than this many.
            len / 256 <= d.len() && unpack(d, len, text)
        });
        if whole { Ok(text) } else { Err(io::ErrorKind::InvalidData.into()) }
    }

    #[cfg(unix)]
    fn read_at(&self, from: u64, to: &mut [u8]) -> io::Result<()> {
        std::os::unix::fs::FileExt::read_exact_at(&self.file, to, from)
    }

    #[cfg(windows)]
    fn read_at(&self, from: u64, to: &mut [u8]) -> io::Result<()> {
        let mut done = 0;
        while done < to.len() {
            match std::os::windows::fs::FileExt::seek_read(&self.file, &mut to[done..], from + done as u64)? {
                0 => return Err(io::ErrorKind::UnexpectedEof.into()),
                n => done += n,
            }
        }
        Ok(())
    }

    /// Every part, one after the other.
    pub fn each(&self, mut f: impl FnMut(Part)) -> io::Result<()> {
        let mut room = Room::default();
        for i in 0..self.blocks() {
            parts(self.read(i, &mut room)?).for_each(&mut f);
        }
        Ok(())
    }
}

// ---- which parts count -------------------------------------------------------

/// Quick for paths, which nobody chooses to be slow.
#[derive(Default)]
pub struct Quick(u64);

impl Hasher for Quick {
    fn write(&mut self, b: &[u8]) {
        let mut add = |n: u64| self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517c_c1b7_2722_0a95);
        let mut all = b.chunks_exact(8);
        for c in &mut all {
            add(u64::from_le_bytes(c.try_into().unwrap()));
        }
        add(all.remainder().iter().fold(b.len() as u64, |n, c| n << 8 | *c as u64));
    }
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 29
    }
}

pub type Paths = HashSet<String, BuildHasherDefault<Quick>>;

/// The folders that the news tell about, which no longer count in the list.
pub struct Told<'a>(HashSet<&'a str, BuildHasherDefault<Quick>>);

impl<'a> Told<'a> {
    pub fn by(news: &'a [u8]) -> Told<'a> {
        Told(parts(news).map(|p| p.dir).collect())
    }

    pub fn has(&self, dir: &str) -> bool {
        !self.0.is_empty() && self.0.contains(dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_read_as_it_was_written() {
        let base = std::env::temp_dir().join(format!("zeph-list-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let mut names = Vec::new();
        put_line(&mut names, "Ünï kite.txt", false, false);
        put_line(&mut names, ".config", true, true);
        let mut out = Out::new(&base, "own").unwrap();
        for i in 0..5000 {
            let (sort, dir) = (if i == 0 { Sort::Top } else { Sort::Plain }, format!("/home/ada/{i}"));
            out.put(&Part { sort, dir: &dir, time: 0xabcdef + i, names: &names }).unwrap();
        }
        out.finish(&path(&base, "own")).unwrap();
        let l = List::open(&path(&base, "own")).unwrap();
        assert!(l.blocks() > 1);
        let mut n = 0;
        l.each(|p| {
            assert_eq!((p.dir, p.time, p.sort == Sort::Top), (format!("/home/ada/{n}").as_str(), 0xabcdef + n, n == 0));
            let v: Vec<Line> = lines(p.names).collect();
            assert_eq!((v[0].name, v[0].plain, v[0].dir, v[0].hidden), ("Ünï kite.txt".as_bytes(), Some(&b"uni kite.txt"[..]), false, false));
            assert_eq!((v[1].name, v[1].plain, v[1].dir, v[1].hidden, v.len()), (&b".config"[..], None, true, true, 2));
            n += 1;
        }).unwrap();
        assert_eq!(n, 5000);

        // One that was cut off or is something else is no list.
        let whole = std::fs::read(path(&base, "own")).unwrap();
        for bad in [&whole[..whole.len() - 1], &whole[..10], b"", &[0; 64], &[&[255; 24][..], MAGIC].concat()] {
            std::fs::write(path(&base, "bad"), bad).unwrap();
            assert!(List::open(&path(&base, "bad")).is_err());
        }
        assert_eq!(std::fs::read_dir(&base).unwrap().count(), 2, "nothing half made is left");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn broken_parts_end_the_list() {
        for bad in [&b">5 0 /x\nf a\n"[..], b">", b"> ", b"x4 0 /x\nf a\n", b">ffffffffffffffff 0 /x\nf a\n", b">4 0 /\xff\nf a\n"] {
            assert_eq!(parts(bad).count(), 0);
        }
        assert_eq!(parts(b">4 0 /x\nf a\n>0 0 /y\n").count(), 2);
    }
}
