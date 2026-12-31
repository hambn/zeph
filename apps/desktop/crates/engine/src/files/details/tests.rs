use super::super::scene::Scene;
use super::super::tags::tests::{flac, mp3, paper, photo};
use super::super::index::{OWN, Tells, Walk};
use super::super::keeper::{self, HOUR, MONTH, State};
use super::super::list::{self, lines};
use super::super::news;
use super::*;
use crate::{dirs, os};
use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::time::Instant;

fn keep(base: &Path, walk: &Walk, changed: bool, stop: &dyn Fn() -> bool) -> std::io::Result<bool> {
    keeper::keep(base, walk, &mut Own, changed, stop)
}

/// Do what the thread that reads them does.
pub fn follow(s: &Scene) -> bool {
    s.list();
    keep(&s.base, &s.walk(), true, &|| false).unwrap()
}

/// All that is kept, as "path: shown".
fn kept(s: &Scene) -> Vec<String> {
    let mut v = Vec::new();
    news::counted(&s.base, LIST, |p| {
        for l in p.names.split(|c| *c == b'\n').filter_map(Line::of) {
            v.push(format!("{}/{}: {}", p.dir, l.name, l.shown)[s.home.len() + 1..].to_string());
        }
    })
    .unwrap();
    v.sort();
    v
}

/// As if the last look at every file was long ago.
fn later(s: &Scene, by: u64) {
    let mut state = State::read(&s.base, LIST);
    state.checked = state.checked.saturating_sub(by);
    state.places.iter_mut().for_each(|p| p.0 = p.0.saturating_sub(by));
    state.write(&s.base, LIST).unwrap();
}

#[test]
fn details_are_kept_and_follow_the_files() {
    let s = Scene::new("details", Tells::Time);
    s.put("Music/01.mp3", &mp3("Björk", "Jóga", "Homogenic"));
    s.put("Music/02.flac", &flac(&["ARTIST=Can", "TITLE=Vitamin C"]));
    s.put("Papers/scan.pdf", &paper(b"(A Study)", "A. Writer"));
    s.put("Papers/none.pdf", b"nothing");
    s.put("Papers/.hidden.mp3", &mp3("Nobody", "", ""));
    s.file("Papers/plain.txt");
    assert!(follow(&s));
    let first = ["Music/01.mp3: Björk · Jóga · Homogenic · 1995", "Music/02.flac: Can · Vitamin C"];
    assert_eq!(kept(&s)[..2], first);
    assert_eq!(kept(&s).len(), 3, "{:?}", kept(&s));
    let walk = s.walk();
    assert!(!keep(&s.base, &walk, true, &|| false).unwrap() && !keep(&s.base, &walk, false, &|| false).unwrap());

    // Written over: its folder does not tell, so that takes a while.
    s.put("Music/02.flac", &flac(&["ARTIST=Can", "TITLE=Halleluhwah"]));
    assert!(!keep(&s.base, &walk, true, &|| false).unwrap());
    later(&s, HOUR + 1);
    assert!(keep(&s.base, &walk, false, &|| false).unwrap());
    assert_eq!(kept(&s)[1], "Music/02.flac: Can · Halleluhwah");

    // One more, one less, one with another name, and a folder that is gone.
    s.put("Music/03.mp3", &mp3("Neu!", "Hallogallo", ""));
    fs::remove_file(s.at("Music/01.mp3")).unwrap();
    fs::rename(s.at("Music/02.flac"), s.at("Music/2.flac")).unwrap();
    fs::remove_dir_all(s.at("Papers")).unwrap();
    s.put("Photos/x.jpg", &photo("Canon", "Canon EOS R5", "2023:06:14 12:00:00"));
    assert!(follow(&s));
    let v = kept(&s);
    assert_eq!(v[..2], ["Music/03.mp3: Neu! · Hallogallo · 1995", "Music/2.flac: Can · Halleluhwah"]);
    assert!(v.len() == 3 && v[2].starts_with("Photos/x.jpg: ") && v[2].contains("Canon EOS R5"), "{v:?}");
}

/// It can be told to stop at any file, and loses nothing.
#[test]
fn reading_goes_on_where_it_stopped() {
    let s = Scene::new("stopped", Tells::Time);
    for i in 0..30 {
        s.put(&format!("{}/{i}.mp3", i % 4), &mp3("Same", &format!("Song {i}"), ""));
    }
    s.list();
    let walk = s.walk();
    let mut had = 0;
    for _ in 0..40 {
        // Every time there is time for one or two.
        let left = Cell::new(3);
        let stop = || left.replace(left.get().max(1) - 1) <= 1;
        keep(&s.base, &walk, true, &stop).unwrap();
        let n = kept(&s).len();
        assert!(n >= had);
        had = n;
    }
    assert_eq!(had, 30);
    assert!(!keep(&s.base, &walk, true, &|| false).unwrap(), "all was read");
}

/// What is on a drive that was taken out is known for a while.
#[test]
fn drives_come_and_go() {
    let mut s = Scene::new("away", Tells::Time);
    let drive = s.base.parent().unwrap().join("drive");
    fs::create_dir_all(&drive).unwrap();
    fs::write(drive.join("a.mp3"), mp3("Far", "Away", "")).unwrap();
    s.put("b.mp3", &mp3("Near", "By", ""));
    s.more = vec![dirs::text(&drive)];
    let there = |s: &Scene| {
        let mut n = 0;
        news::counted(&s.base, LIST, |p| n += lines(p.names).count()).unwrap();
        n
    };
    assert!(follow(&s));
    assert_eq!(there(&s), 2);
    fs::rename(&drive, drive.with_extension("out")).unwrap();
    s.more.clear();
    follow(&s);
    assert_eq!(there(&s), 2);
    later(&s, MONTH + 1);
    follow(&s);
    assert_eq!(there(&s), 1);
}

#[test]
fn a_broken_list_is_made_again() {
    let s = Scene::new("broken", Tells::Time);
    s.put("b.mp3", &mp3("Near", "By", ""));
    assert!(follow(&s));
    fs::write(list::path(&s.base, LIST), b"what is this").unwrap();
    s.list();
    let _ = keep(&s.base, &s.walk(), true, &|| false);
    later(&s, HOUR + 1);
    keep(&s.base, &s.walk(), true, &|| false).unwrap();
    assert_eq!(kept(&s), ["b.mp3: Near · By · 1995"]);
    for l in [&b""[..], b"short", &[0x10; 16], &[0xff; 40]] {
        assert!(Line::of(l).is_none());
    }
}

/// How long the first time takes, and one when nothing changed: `ZEPH_LISTS`
/// is where `find` measured, `ZEPH_ROOT` other files than those of the user.
#[test]
#[ignore]
fn measure() {
    let base = std::path::PathBuf::from(std::env::var("ZEPH_LISTS").unwrap());
    let roots = || match std::env::var("ZEPH_ROOT") {
        Ok(r) => super::super::index::Roots { all: vec![super::super::index::Root { path: r, tells: Tells::Time, own: true }], stops: Vec::new() },
        _ => os::files::roots(),
    };
    fs::create_dir_all(&base).unwrap();
    if !list::path(&base, OWN).is_file() {
        super::super::index::write(&base, roots(), || {}).unwrap();
    }
    let walk = Walk::new(roots());
    for (what, by) in [("first", 0), ("nothing new", 0), ("every file again", HOUR + 1)] {
        let mut state = State::read(&base, LIST);
        state.checked = state.checked.saturating_sub(by);
        state.write(&base, LIST).unwrap();
        let (t, cpu) = (Instant::now(), sys::thread_time());
        let new = keep(&base, &walk, true, &|| false).unwrap();
        let size = |p| fs::metadata(p).map_or(0, |m| m.len()) >> 10;
        eprintln!("{what}: {new} in {:?}, {:?} of the processor, {} and {} KB", t.elapsed(), sys::thread_time() - cpu, size(list::path(&base, LIST)), size(list::news_path(&base, LIST)));
    }
}
