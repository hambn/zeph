//! What changed since every file was listed.
//!
//! NTFS writes down in which folders names came and went. Elsewhere a folder
//! has another time then, and asking for that is much quicker than reading it.
//! So nothing has to watch: when somebody looks, only the folders that changed
//! are read again. They go into a small list beside each of the two, which
//! counts more than what is in the large one.

use super::index::{OWN, REST, Roots, Seen, Tells, Walk};
use super::list::{self, List, Out, Part, Paths, Sort, Told, parts, put};
use super::same;
use crate::{dirs, os};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::{self, ErrorKind};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// News that have grown larger than this become part of the list.
pub const SMALL: usize = 768 << 10;
/// Even lists that are kept up to date are made anew after so long.
const WEEK: u64 = 7 * 86400;
/// How often the notes of the drives are read for the second list.
const MINUTE: Duration = Duration::from_secs(60);

/// Folders in which something came or went, and folders that are new where
/// they are now.
#[derive(Default)]
pub struct Changed {
    pub folders: HashSet<String>,
    pub new: HashSet<String>,
}

/// How far a drive's own notes were read: which notes, and up to where.
pub type Mark = (u64, i64);

/// How fresh a list is: when it was made, when places that don't tell what
/// changed were looked through, and how far the notes of the others were read.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    made: u64,
    looked: u64,
    drives: Vec<(String, Mark)>,
}

/// Of both lists. Held by whoever changes them.
pub static STATES: Mutex<Option<[State; 2]>> = Mutex::new(None);

impl State {
    pub fn now(roots: &Roots) -> State {
        let mut s = State { made: crate::time::now(), looked: crate::time::now(), drives: Vec::new() };
        s.join(roots);
        s
    }

    /// Begin with the notes of drives that are new, and end with those that
    /// are gone.
    fn join(&mut self, roots: &Roots) {
        let with: Vec<&str> = roots.all.iter().filter(|r| r.tells == Tells::Drive).map(|r| os::files::drive(&r.path)).collect();
        self.drives.retain(|d| with.contains(&d.0.as_str()));
        for d in with {
            if !self.drives.iter().any(|x| x.0 == d) && let Some(m) = os::files::mark(d) {
                self.drives.push((d.into(), m));
            }
        }
    }

    pub fn read(base: &Path, list: &str) -> Option<State> {
        let text = std::fs::read_to_string(base.join(format!("{list}.at"))).ok()?;
        let mut lines = text.lines();
        let (made, looked) = lines.next()?.split_once(' ')?;
        let drive = |l: &str| {
            let mut p = l.splitn(3, ' ');
            let mark = (p.next()?.parse().ok()?, p.next()?.parse().ok()?);
            Some((p.next()?.to_string(), mark))
        };
        Some(State { made: made.parse().ok()?, looked: looked.parse().ok()?, drives: lines.map(drive).collect::<Option<_>>()? })
    }

    pub fn write(&self, base: &Path, list: &str) -> io::Result<()> {
        let mut s = format!("{} {}\n", self.made, self.looked);
        for (d, (id, at)) in &self.drives {
            s += &format!("{id} {at} {d}\n");
        }
        dirs::write(&base.join(format!("{list}.at")), s.as_bytes())
    }
}

fn read_states(base: &Path) -> Option<[State; 2]> {
    let there = [OWN, REST].iter().all(|l| list::path(base, l).is_file());
    there.then(|| Some([State::read(base, OWN)?, State::read(base, REST)?])).flatten()
}

/// Look at the states, unless the lists are being changed right now.
fn with<T>(f: impl FnOnce(&Option<[State; 2]>) -> T) -> Option<T> {
    let mut s = STATES.try_lock().ok()?;
    if s.is_none() {
        *s = read_states(&dirs::cache());
    }
    Some(f(&s))
}

fn age(t: u64) -> u64 {
    crate::time::now().checked_sub(t).unwrap_or(u64::MAX)
}

/// Whether every file has to be listed again.
pub fn stale() -> bool {
    with(|s| s.as_ref().is_none_or(|s| age(s[0].made) > WEEK)).unwrap_or(false)
}

/// Whether it is worth looking for changes: the last time was not just now.
pub fn due() -> bool {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    // Notes are read in a moment, asking every folder takes a little longer.
    let Some(pause) = with(|s| s.as_ref().map(|s| if s[0].drives.is_empty() { 10 } else { 2 })).flatten() else { return false };
    let mut last = LAST.lock().unwrap();
    let due = last.is_none_or(|t| t.elapsed() > Duration::from_secs(pause));
    if due {
        *last = Some(Instant::now());
    }
    due
}

/// Put what changed into the lists for `find`. True when they are now others.
/// Places that don't tell what changed, and the second list where drives don't,
/// are looked through only `after` some time. An error means that every file
/// has to be listed again.
pub fn catch_up(after: Duration) -> io::Result<bool> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    // Somebody else is at it.
    let Ok(mut held) = STATES.try_lock() else { return Ok(false) };
    let base = dirs::cache();
    let mut states = held.take().or_else(|| read_states(&base)).ok_or(ErrorKind::NotFound)?;
    let walk = Walk::new(os::files::roots());
    let slow = age(states[1].looked) >= after.as_secs();
    let mut new = follow(&base, OWN, &walk, &mut states[0], slow)?;
    let mut last = LAST.lock().unwrap();
    if slow || (!states[1].drives.is_empty() && last.is_none_or(|t| t.elapsed() > MINUTE)) {
        new |= follow(&base, REST, &walk, &mut states[1], slow)?;
        *last = Some(Instant::now());
    }
    new |= slow && os::files::list_guests(false);
    *held = Some(states);
    if new {
        super::inside::renew();
    }
    Ok(new)
}

fn follow(base: &Path, list: &str, walk: &Walk, state: &mut State, slow: bool) -> io::Result<bool> {
    let old = state.clone();
    state.join(&walk.roots);
    let mut changed = Changed::default();
    for (d, mark) in &mut state.drives {
        os::files::changed(d, mark, &mut changed).ok_or(ErrorKind::NotFound)?;
    }
    if slow {
        state.looked = crate::time::now();
    }
    let new = apply(base, list, walk, &changed, slow)?;
    // Not every little step is worth a write: reading some notes twice is quick.
    let far = old.drives.len() != state.drives.len() || old.drives.iter().zip(&state.drives).any(|(a, b)| b.1.1 - a.1.1 > 4 << 20);
    if new || slow || far {
        state.write(base, list)?;
    }
    Ok(new)
}

/// Every folder of a list as it is now.
pub fn counted(base: &Path, list: &str, mut f: impl FnMut(Part)) -> io::Result<()> {
    // The news first: when both are being made one, nothing is missed.
    let news = std::fs::read(list::news_path(base, list)).unwrap_or_default();
    each(&List::open(&list::path(base, list))?, &news, &mut f)
}

pub fn each(main: &List, news: &[u8], f: &mut impl FnMut(Part)) -> io::Result<()> {
    let told = Told::by(news);
    main.each(|p| {
        if !told.has(p.dir) {
            f(p);
        }
    })?;
    parts(news).filter(|p| p.sort != Sort::Gone).for_each(f);
    Ok(())
}

/// The folder above, as it is written in a list.
fn above(dir: &str) -> [&str; 2] {
    let i = dir.trim_end_matches('/').rfind('/').unwrap_or(0);
    [&dir[..i], &dir[..(i + 1).min(dir.len())]]
}

/// Whether a folder or one above it is among these.
fn is_below(dir: &str, tops: &Paths) -> bool {
    !tops.is_empty() && (tops.contains(dir) || dir.bytes().enumerate().any(|(i, c)| c == b'/' && (tops.contains(&dir[..i]) || tops.contains(&dir[..=i]))))
}

/// Read the folders that changed again, and those that are new.
fn apply(base: &Path, list: &str, walk: &Walk, changed: &Changed, slow: bool) -> io::Result<bool> {
    let tops = if list == OWN { walk.own() } else { walk.rest(base)? };
    let main = List::open(&list::path(base, list))?;
    let old = std::fs::read(list::news_path(base, list)).unwrap_or_default();
    let asks = |p: &Part| match walk.tells(p.dir) {
        Tells::Drive => changed.folders.contains(p.dir),
        Tells::Time => (slow || list == OWN) && walk.time(p.dir) != Some(p.time),
        Tells::Far => slow && walk.time(p.dir) != Some(p.time),
        Tells::Nothing => slow,
    };
    let mut again: BTreeMap<String, (Sort, Seen)> = BTreeMap::new();
    let (mut lost, mut known) = (Paths::default(), Paths::default());
    let mut new = false;
    each(&main, &old, &mut |p| {
        if p.sort == Sort::Top && !tops.contains(p.dir) {
            lost.insert(p.dir.into());
            return;
        }
        if tops.contains(p.dir) {
            known.insert(p.dir.into());
        }
        if !asks(&p) {
            return;
        }
        match walk.read(p.dir, list) {
            Some(s) => {
                let differs = s.names != p.names || s.other != (p.sort == Sort::Other);
                new |= differs;
                if differs || s.time != p.time || s.inner.iter().any(|i| changed.new.contains(i)) {
                    again.insert(p.dir.into(), (if p.sort == Sort::Top { Sort::Top } else { Sort::Plain }, s));
                }
            }
            None => _ = lost.insert(p.dir.into()),
        }
    })?;
    // Another folder where one was before, with all that is in it.
    let other = |p: &&String| changed.new.contains(*p) || (cfg!(windows) && walk.is_root(p) && changed.new.iter().any(|n| same(n, p)));
    let mut todo: BTreeSet<String> = again.values().flat_map(|a| &a.1.inner).chain(&tops).filter(other).cloned().collect();
    lost.extend(todo.iter().cloned());
    again.retain(|d, _| !is_below(d, &lost));
    todo.retain(|t| !above(t).iter().any(|a| is_below(a, &lost)));
    if !again.is_empty() {
        let inner: HashSet<&str> = again.values().flat_map(|a| a.1.inner.iter().map(String::as_str)).collect();
        each(&main, &old, &mut |p| {
            if inner.contains(p.dir) {
                known.insert(p.dir.into());
            } else if p.sort != Sort::Top && above(p.dir).iter().any(|a| again.contains_key(*a)) {
                lost.insert(p.dir.into());
            }
        })?;
        todo.extend(inner.into_iter().filter(|i| !known.contains(*i)).map(String::from));
    }
    // Unless they are not there because there was no room for them.
    if !main.is_full(base, list) {
        todo.extend(tops.iter().filter(|t| !known.contains(*t)).cloned());
    }

    // What is new goes to a file of its own, as it may be a whole drive.
    let mut more = Out::new(base, &format!("{list}-more"))?;
    walk.all(list, todo.into_iter().map(|t| (if tops.contains(&t) { Sort::Top } else { Sort::Plain }, t)).map(|(s, t)| (t, s)).collect(), &mut more)?;
    if again.is_empty() && lost.is_empty() && more.is_empty() {
        return Ok(false);
    }
    new |= !lost.is_empty() || !more.is_empty();

    let mut gone: BTreeSet<String> = parts(&old).filter(|p| p.sort == Sort::Gone).map(|p| p.dir.into()).collect();
    if !lost.is_empty() {
        main.each(|p| {
            if is_below(p.dir, &lost) {
                gone.insert(p.dir.into());
            }
        })?;
    }
    let mut news = Vec::new();
    for dir in &gone {
        put(&mut news, &Part { sort: Sort::Gone, dir, time: 0, names: b"" });
    }
    for p in parts(&old).filter(|p| p.sort != Sort::Gone && !again.contains_key(p.dir) && !is_below(p.dir, &lost)) {
        put(&mut news, &p);
    }
    for (dir, (sort, s)) in &again {
        put(&mut news, &Part { sort: if s.other { Sort::Other } else { *sort }, dir, time: s.time, names: &s.names });
    }
    let path = base.join(format!("{list}-more.list"));
    let size = news.len() + more.size() as usize;
    more.finish(&path)?;
    let more = List::open(&path)?;
    let done = if size <= SMALL { add(&mut news, &more).and_then(|_| dirs::write(&list::news_path(base, list), &news)) } else { merge(base, list, &main, &news, Some(&more)) };
    drop(more);
    let _ = std::fs::remove_file(path);
    done.map(|_| new)
}

fn add(news: &mut Vec<u8>, more: &List) -> io::Result<()> {
    let mut room = list::Room::default();
    for i in 0..more.blocks() {
        news.extend_from_slice(more.read(i, &mut room)?);
    }
    Ok(())
}

/// Make one list of all.
pub fn merge(base: &Path, list: &str, main: &List, news: &[u8], more: Option<&List>) -> io::Result<()> {
    let mut out = Out::new(base, list)?;
    let mut done = Ok(());
    each(main, news, &mut |p| {
        if done.is_ok() {
            done = out.put(&p);
        }
    })?;
    more.map_or(Ok(()), |m| {
        m.each(|p| {
            if done.is_ok() {
                done = out.put(&p);
            }
        })
    })?;
    done?;
    out.finish(&list::path(base, list))?;
    // There may be none yet, when this much changed at once.
    let _ = std::fs::remove_file(list::news_path(base, list));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::scene::Scene;
    use super::*;
    use std::fs;

    fn state(s: &Scene) -> [State; 2] {
        super::super::index::write(&s.base, s.roots(), || {}).unwrap()
    }

    /// As drives tell it.
    fn changed(s: &Scene, folders: &[&str], new: &[&str]) -> bool {
        let all = |v: &[&str]| v.iter().map(|p| s.at(p)).collect();
        let (walk, changed) = (s.walk(), Changed { folders: all(folders), new: all(new) });
        let own = apply(&s.base, OWN, &walk, &changed, false).unwrap();
        apply(&s.base, REST, &walk, &changed, false).unwrap() | own
    }

    #[test]
    fn what_changed_is_found() {
        let s = Scene::new("news", Tells::Drive);
        ["Docs/kite one.txt", "Docs/Old/deep/kite two.txt", "Docs/Old b/kite three.txt", "Pics/kite.png"].iter().for_each(|f| s.file(f));
        state(&s);
        assert_eq!(s.listed(OWN, "kite"), ["Docs/Old b/kite three.txt", "Docs/Old/deep/kite two.txt", "Docs/kite one.txt", "Pics/kite.png"]);
        assert!(!changed(&s, &["Docs", "Pics", "Elsewhere"], &[]), "nothing is different");

        // A new file, one less, and a folder with everything in it renamed.
        s.file("Pics/kite new.png");
        fs::remove_file(s.at("Docs/kite one.txt")).unwrap();
        fs::rename(s.at("Docs/Old"), s.at("Docs/New")).unwrap();
        assert!(changed(&s, &["Docs", "Pics"], &["Docs/New"]));
        assert_eq!(s.listed(OWN, "kite"), ["Docs/New/deep/kite two.txt", "Docs/Old b/kite three.txt", "Pics/kite new.png", "Pics/kite.png"]);

        // Another folder takes a name that is known already.
        fs::rename(s.at("Docs/Old b"), s.at("Docs/x")).unwrap();
        fs::rename(s.at("Docs/New"), s.at("Docs/Old b")).unwrap();
        assert!(changed(&s, &["Docs"], &["Docs/x", "Docs/Old b"]));
        assert_eq!(s.listed(OWN, "kite"), ["Docs/Old b/deep/kite two.txt", "Docs/x/kite three.txt", "Pics/kite new.png", "Pics/kite.png"]);

        // A folder goes with all that is in it, and comes back empty.
        fs::remove_dir_all(s.at("Docs/Old b")).unwrap();
        assert!(changed(&s, &["Docs", "Docs/Old b", "Docs/Old b/deep"], &[]));
        fs::create_dir(s.at("Docs/Old b")).unwrap();
        assert!(changed(&s, &["Docs"], &["Docs/Old b"]));
        assert_eq!(s.listed(OWN, "kite"), ["Docs/x/kite three.txt", "Pics/kite new.png", "Pics/kite.png"]);
        assert_eq!(s.find("kite three"), ["Docs/x/kite three.txt"]);
    }

    /// Where drives tell nothing, the times of the folders do.
    #[test]
    fn times_tell_what_changed() {
        let s = Scene::new("times", Tells::Time);
        ["Docs/kite one.txt", "Docs/Old/deep/kite two.txt", ".cfg/kite/a.txt", "work/target/kite.o"].iter().for_each(|f| s.file(f));
        // Long ago, as a folder of this moment is asked again.
        let ago = |p: &str| fs::File::open(s.at(p)).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(9000)).unwrap();
        if cfg!(unix) {
            ["", "Docs", "Docs/Old", "Docs/Old/deep", ".cfg", ".cfg/kite", "work", "work/target"].iter().for_each(|p| ago(p));
        }
        let mut states = state(&s);
        assert_eq!(s.listed(OWN, "kite"), ["Docs/Old/deep/kite two.txt", "Docs/kite one.txt"]);
        assert_eq!(s.listed(REST, "kite"), [".cfg/kite", "work/target/kite.o"]);
        let mut follow = |slow| {
            let [own, rest] = &mut states;
            super::follow(&s.base, OWN, &s.walk(), own, slow).unwrap() | super::follow(&s.base, REST, &s.walk(), rest, slow).unwrap()
        };
        assert!(!follow(true));

        fs::rename(s.at("Docs/Old"), s.at("Docs/New")).unwrap();
        s.file(".cfg/kite/new kite.txt");
        assert!(follow(false));
        assert_eq!(s.listed(OWN, "kite"), ["Docs/New/deep/kite two.txt", "Docs/kite one.txt"]);
        assert_eq!(s.listed(REST, "kite"), [".cfg/kite", "work/target/kite.o"], "the second list waits");
        assert!(follow(true));
        assert_eq!(s.listed(REST, "kite"), [".cfg/kite", ".cfg/kite/new kite.txt", "work/target/kite.o"]);

        // A folder becomes one that a program fills, and is one of the user's again.
        s.file("Docs/CACHEDIR.TAG");
        assert!(follow(true));
        assert_eq!((s.listed(OWN, "kite").len(), s.listed(REST, "kite").len()), (0, 5));
        fs::remove_file(s.at("Docs/CACHEDIR.TAG")).unwrap();
        assert!(follow(true));
        assert_eq!((s.listed(OWN, "kite").len(), s.listed(REST, "kite").len()), (2, 3));
        assert!(!follow(true));
    }

    /// Such as a stick that is plugged in, and pulled out.
    #[test]
    fn a_place_to_begin_at_may_come_and_go() {
        let mut s = Scene::new("begin", Tells::Time);
        ["a kite.txt", "stick/My/kite.pdf", "stick/.hidden/kite.cfg"].iter().for_each(|f| s.file(f));
        s.stops.push(s.at("stick"));
        let mut states = state(&s);
        let mut follow = |s: &Scene| {
            let [own, rest] = &mut states;
            super::follow(&s.base, OWN, &s.walk(), own, true).unwrap() | super::follow(&s.base, REST, &s.walk(), rest, true).unwrap()
        };
        assert_eq!(s.listed(OWN, "kite"), ["a kite.txt"]);
        s.stops.clear();
        s.more.push(s.at("stick"));
        assert!(follow(&s));
        assert_eq!((s.listed(OWN, "kite"), s.listed(REST, "kite")), (vec!["a kite.txt".into(), "stick/My/kite.pdf".into()], vec!["stick/.hidden/kite.cfg".into()]));
        s.stops.push(s.more.pop().unwrap());
        assert!(follow(&s));
        assert_eq!((s.listed(OWN, "kite"), s.listed(REST, "kite").len()), (vec!["a kite.txt".into()], 0));
    }

    #[test]
    fn many_changes_become_part_of_the_first_list() {
        let s = Scene::new("merge", Tells::Drive);
        s.file("Docs/a kite.txt");
        state(&s);
        let long = "a long name that takes some room ".repeat(5);
        for i in 0..14000 {
            s.file(&format!("More/{}/{long}{i}", i % 7));
        }
        fs::rename(s.at("Docs"), s.at("Papers")).unwrap();
        assert!(changed(&s, &["", "More"], &["More", "Papers"]));
        assert!(!list::news_path(&s.base, OWN).exists());
        assert_eq!((s.listed(OWN, "kite"), s.listed(OWN, "long name").len()), (vec!["Papers/a kite.txt".to_string()], 14000));
        fs::remove_dir_all(s.at("More")).unwrap();
        assert!(changed(&s, &["", "More"], &[]));
        assert_eq!(s.listed(OWN, "long name").len(), 0);
    }

    #[test]
    fn state_is_kept() {
        let s = Scene::new("state", Tells::Drive);
        let state = State { made: 7, looked: 9, drives: vec![("C:/".into(), (134429219512712825, 176499080)), ("/run/media/My stick".into(), (1, -2))] };
        state.write(&s.base, OWN).unwrap();
        assert_eq!(State::read(&s.base, OWN), Some(state));
    }

    /// As Windows itself tells it. Skipped on a drive that keeps no notes.
    #[cfg(windows)]
    #[test]
    fn the_drive_tells_what_changed() {
        let s = Scene::new("told", Tells::Drive);
        s.file("Docs/Old/kite one.txt");
        let [mut state, _] = state(&s);
        if state.drives.is_empty() {
            return;
        }
        let follow = |state: &mut State| super::follow(&s.base, OWN, &s.walk(), state, false).unwrap();
        s.file("Docs/Новый/kite ünï.txt");
        fs::rename(s.at("Docs/Old"), s.at("Docs/Renamed")).unwrap();
        assert!(follow(&mut state));
        assert_eq!(s.listed(OWN, "kite"), ["Docs/Renamed/kite one.txt", "Docs/Новый/kite ünï.txt"]);
        fs::remove_file(s.at("Docs/Renamed/kite one.txt")).unwrap();
        assert!(follow(&mut state));
        assert_eq!(s.find("kite"), ["Docs/Новый/kite ünï.txt"]);
        assert!(!follow(&mut state));
        // Notes that were begun anew say nothing about before.
        state.drives[0].1.0 += 1;
        assert!(super::follow(&s.base, OWN, &s.walk(), &mut state, false).is_err());
    }

    /// How long it takes to look for changes on this computer, with the lists
    /// in `XDG_CACHE_HOME`.
    #[test]
    #[ignore]
    fn measure_catching_up() {
        super::super::build_index(&|| {}).unwrap();
        for (what, after) in [("own", 3600), ("own again", 3600), ("everything", 0)] {
            let (t, cpu) = (Instant::now(), sys::thread_time());
            let new = catch_up(Duration::from_secs(after)).unwrap();
            eprintln!("{what}: {new} in {:?}, {:?} of the processor", t.elapsed(), sys::thread_time() - cpu);
        }
    }
}
