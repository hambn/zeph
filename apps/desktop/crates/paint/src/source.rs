//! Reading a picture a little at a time, wherever it is.

use std::io::{Read, Seek, SeekFrom};

pub trait From: Read + Seek {}
impl<T: Read + Seek> From for T {}

/// How much is read at once.
const PIECE: usize = 32 << 10;

pub struct Source<'a> {
    from: Box<dyn From + 'a>,
    buf: Vec<u8>,
    i: usize,
    /// Where in the whole the end of `buf` is.
    end: u64,
    /// Nothing comes after `buf`.
    over: bool,
}

impl<'a> Source<'a> {
    pub fn new(from: impl Read + Seek + 'a) -> Source<'a> {
        Source { from: Box::new(from), buf: Vec::new(), i: 0, end: 0, over: false }
    }

    pub fn of(d: &'a [u8]) -> Source<'a> {
        Source::new(std::io::Cursor::new(d))
    }

    /// Go somewhere, which costs nothing when that was read already.
    pub fn seek(&mut self, to: u64) -> Option<()> {
        let begin = self.end - self.buf.len() as u64;
        if (begin..=self.end).contains(&to) {
            self.i = (to - begin) as usize;
        } else {
            self.from.seek(SeekFrom::Start(to)).ok()?;
            self.buf.clear();
            (self.i, self.end, self.over) = (0, to, false);
        }
        Some(())
    }

    pub fn at(&self) -> u64 {
        self.end - (self.buf.len() - self.i) as u64
    }

    pub fn skip(&mut self, n: usize) -> Option<()> {
        self.seek(self.at() + n as u64)
    }

    pub fn len(&mut self) -> u64 {
        let n = self.from.seek(SeekFrom::End(0)).unwrap_or(0);
        let _ = self.from.seek(SeekFrom::Start(self.end));
        n
    }

    /// What is there without reading: at least `n` bytes, if there are any.
    #[inline(always)]
    pub fn ahead(&mut self, n: usize) -> &[u8] {
        if self.buf.len() - self.i < n && !self.over {
            self.more(n);
        }
        &self.buf[self.i..]
    }

    #[cold]
    fn more(&mut self, n: usize) {
        self.buf.drain(..self.i);
        self.i = 0;
        let had = self.buf.len();
        let want = n.saturating_sub(had).max(PIECE);
        let _ = self.from.by_ref().take(want as u64).read_to_end(&mut self.buf);
        self.end += (self.buf.len() - had) as u64;
        self.over = self.buf.len() - had < want;
    }

    /// Go past what is there already.
    #[inline(always)]
    pub fn pass(&mut self, n: usize) {
        self.i = (self.i + n).min(self.buf.len());
    }

    pub fn byte(&mut self) -> Option<u8> {
        let b = *self.ahead(1).first()?;
        self.i += 1;
        Some(b)
    }

    /// So many bytes, or nothing.
    pub fn take(&mut self, n: usize) -> Option<Vec<u8>> {
        let v = self.ahead(n).get(..n)?.to_vec();
        self.i += n;
        Some(v)
    }

    /// A number with its high byte first.
    pub fn be16(&mut self) -> Option<usize> {
        Some((self.byte()? as usize) << 8 | self.byte()? as usize)
    }

    pub fn be32(&mut self) -> Option<usize> {
        Some(self.be16()? << 16 | self.be16()?)
    }
}
