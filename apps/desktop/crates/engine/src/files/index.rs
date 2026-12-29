//! The list of every file.
//!
//! One part per folder: a line with the length of what follows and the path
//! (">12 /home/ada"), then a line per thing inside it ("d name" for a folder,
//! "f name" for a file). Reading it straight through is the search. What
//! changed since is in a second list of the same form; see `news`.

use super::news::{self, State};
use super::same;
use crate::{dirs, os};
use crate::kinds::Kind;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Folders that programs fill, which say so with a file of this name.
const MARKS: [&str; 2] = ["CACHEDIR.TAG", "pyvenv.cfg"];
/// Those that don't say so.
const SKIP: [&str; 8] = ["node_modules", "target", "__pycache__", "site-packages", "vendor", "dist", "build", "snap"];
/// What the user leaves out as well: names, or whole paths.
static LEFT_OUT: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Say what to leave out. True when that is something new.
pub fn leave_out(v: &[&str]) -> bool {
    let v: Vec<String> = v.iter().map(|p| dirs::long(p)).collect();
    let mut old = LEFT_OUT.lock().unwrap();
    std::mem::replace(&mut *old, v.clone()) != v
}

pub fn path(base: &Path) -> PathBuf {
    base.join("files")
}

// ---- its form ----------------------------------------------------------------

/// One folder of a list.
pub struct Part<'a> {
    pub dir: &'a str,
    /// Neither this folder nor anything in it is there any more.
    pub gone: bool,
    pub names: &'a [u8],
}

/// The folders of a list, one after the other.
pub struct Parts<'a> {
    text: &'a [u8],
    /// Where the next one begins.
    pub at: usize,
}

pub fn parts(text: &[u8]) -> Parts<'_> {
    Parts { text, at: 0 }
}

impl<'a> Iterator for Parts<'a> {
    type Item = Part<'a>;
    fn next(&mut self) -> Option<Part<'a>> {
        let b = &self.text[self.at..];
        let gone = match b.first()? {
            b'>' => false,
            b'-' => true,
            _ => return None,
        };
        let space = b.iter().take(20).position(|c| *c == b' ')?;
        let len: usize = std::str::from_utf8(&b[1..space]).ok()?.parse().ok()?;
        let line = space + 1 + b[space + 1..].iter().position(|c| *c == b'\n')?;
        let end = line.checked_add(1)?.checked_add(len)?;
        let part = Part { dir: std::str::from_utf8(&b[space + 1..line]).ok()?, gone, names: b.get(line + 1..end)? };
        self.at += end;
        Some(part)
    }
}

pub fn put(out: &mut impl Write, dir: &str, gone: bool, names: &[u8]) -> io::Result<()> {
    writeln!(out, "{}{} {dir}", if gone { '-' } else { '>' }, names.len())?;
    out.write_all(names)
}

// ---- making it ---------------------------------------------------------------

/// Goes through folders, leaving out what nobody looks for.
pub struct Walk {
    pub roots: Vec<String>,
    left: Vec<String>,
    ends: HashMap<String, usize>,
    pub count: usize,
}

impl Walk {
    pub fn new(roots: Vec<String>) -> Walk {
        let left: Vec<String> = LEFT_OUT.lock().unwrap().iter().filter(|l| !l.is_empty()).cloned().collect();
        let roots = roots.into_iter().filter(|r| !left.iter().any(|l| same(l, r.trim_end_matches('/')))).collect();
        Walk { roots, left, ends: HashMap::new(), count: 0 }
    }

    pub fn is_root(&self, dir: &str) -> bool {
        self.roots.iter().any(|r| same(r, dir))
    }

    fn enters(&self, path: &str, name: &str) -> bool {
        !SKIP.contains(&name) && !self.left.iter().any(|l| same(l, if l.contains('/') { path } else { name })) && !self.is_root(path) && !os::files::noise(path)
    }

    /// What is in a folder, a line for each, and the folders to go on with.
    pub fn read(&mut self, dir: &str) -> Option<(String, Vec<String>)> {
        let (mut names, mut inner) = (String::new(), Vec::new());
        let (base, own) = (dir.trim_end_matches('/'), !os::files::programs(dir));
        let mut count = 0;
        for e in std::fs::read_dir(dir).ok()?.flatten() {
            let f = e.file_name();
            let Some(f) = f.to_str() else { continue };
            if MARKS.contains(&f) && !self.is_root(dir) {
                return None;
            }
            if f.contains('\n') || os::files::hidden(&e, f) {
                continue;
            }
            let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
            let _ = writeln!(names, "{} {f}", if is_dir { 'd' } else { 'f' });
            count += 1;
            if is_dir {
                let path = format!("{base}/{f}");
                if self.enters(&path, f) {
                    inner.push(path);
                }
            } else if let Some((_, end)) = f.rsplit_once('.').filter(|p| own && (2..=9).contains(&p.1.len())) {
                *self.ends.entry(end.to_lowercase()).or_default() += 1;
            }
        }
        self.count += count;
        Some((names, inner))
    }

    /// These folders and all below them, the last one first.
    pub fn all(&mut self, mut todo: Vec<String>, mut each: impl FnMut(&str, &str) -> io::Result<()>) -> io::Result<()> {
        while let Some(d) = todo.pop().filter(|_| self.count < 3_000_000) {
            let Some((names, inner)) = self.read(&d).filter(|_| !d.contains('\n')) else { continue };
            each(&d, &names)?;
            if todo.len() < 200_000 {
                todo.extend(inner);
            }
        }
        Ok(())
    }
}

/// Lists every file for `find`. Waits when somebody else is changing the lists,
/// as what to leave out may be new.
pub fn build_index() -> io::Result<usize> {
    let mut state = news::STATE.lock().unwrap();
    let roots = os::files::roots().iter().map(|r| dirs::text(r)).collect();
    let (new, n) = write(&dirs::cache(), roots)?;
    *state = Some(new);
    *ENDINGS.lock().unwrap() = None;
    Ok(n)
}

pub fn write(base: &Path, roots: Vec<String>) -> io::Result<(State, usize)> {
    // What changes from here on is told by the drives, as far as they do that.
    let state = State::now(&roots);
    tidy(base);
    let tmp = path(base).with_extension(format!("part{}", std::process::id()));
    let mut out = io::BufWriter::new(std::fs::File::create(&tmp)?);
    let mut walk = Walk::new(roots);
    walk.all(walk.roots.clone(), |d, names| put(&mut out, d, false, names.as_bytes()))?;
    out.flush()?;
    drop(out);
    std::fs::rename(tmp, path(base))?;
    let _ = std::fs::remove_file(news::path(base));
    state.write(base)?;
    let _ = dirs::write(&base.join("endings"), usual(walk.ends).join(" ").as_bytes());
    Ok((state, walk.count))
}

/// Remove what was left when this was ended in the middle of its work.
fn tidy(base: &Path) {
    let old = |e: &std::fs::DirEntry| e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t.as_secs() > 600));
    for e in std::fs::read_dir(base).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("files.part") && old(e)) {
        let _ = std::fs::remove_file(e.path());
    }
}

// ---- how the user's files end ------------------------------------------------

/// What to offer before the files were listed.
const COMMON: &str = "pdf docx doc odt xlsx csv pptx txt md png jpg svg gif webp mp4 mkv mp3 flac zip iso json appimage epub";
static ENDINGS: Mutex<Option<Arc<Vec<String>>>> = Mutex::new(None);

/// The endings most common among the user's own files.
pub fn endings() -> Arc<Vec<String>> {
    let read = || {
        let found = std::fs::read_to_string(dirs::cache().join("endings")).unwrap_or_default();
        let list = if found.is_empty() { COMMON } else { &found };
        Arc::new(list.split_whitespace().map(String::from).collect())
    };
    ENDINGS.lock().unwrap().get_or_insert_with(read).clone()
}

/// The few most common endings of each kind, so that a thousand pictures
/// don't hide the three films.
fn usual(ends: HashMap<String, usize>) -> Vec<String> {
    let mut ends: Vec<(String, usize)> = ends.into_iter().collect();
    ends.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Kind::ALL.iter().flat_map(|k| ends.iter().filter(|e| Kind::of(&e.0) == Some(*k)).take(6)).map(|e| e.0.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_offered() {
        let many = ["rs", "py", "js", "c", "go", "sh", "lua", "css"].map(|e| (e.to_string(), 900));
        let ends = many.into_iter().chain([("mkv".into(), 3), ("pdf".into(), 1), ("odd".into(), 5000)]).collect();
        assert_eq!(usual(ends), ["pdf", "mkv", "c", "css", "go", "js", "lua", "py"]);
    }

    #[test]
    fn half_made_lists_do_not_stay() {
        let base = std::env::temp_dir().join(format!("zeph-half-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        for (name, age) in [("files.part1", 900), ("files.part2", 5), ("files", 900)] {
            let f = std::fs::File::create(base.join(name)).unwrap();
            f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(age)).unwrap();
        }
        tidy(&base);
        assert_eq!(["files.part1", "files.part2", "files"].map(|n| base.join(n).exists()), [false, true, true]);
        std::fs::remove_dir_all(base).unwrap();
    }
}
