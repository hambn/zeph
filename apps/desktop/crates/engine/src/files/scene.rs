//! A home folder to change, and a place for its lists. Only for tests.

use super::find::{Ask, Found, Want, find_in};
use super::index::{self, Root, Roots, Tells, Walk};
use super::{list, news};
use crate::dirs;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;

pub struct Scene {
    pub base: PathBuf,
    pub home: String,
    tells: Tells,
    /// More places to begin at, and those not to enter.
    pub more: Vec<String>,
    pub stops: Vec<String>,
}

impl Scene {
    pub fn new(name: &str, tells: Tells) -> Scene {
        // %TEMP% is in a hidden folder, whose files count less.
        let top = if cfg!(windows) { PathBuf::from("C:/") } else { std::env::temp_dir() }.join(format!("zeph-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&top);
        fs::create_dir_all(top.join("lists")).unwrap();
        fs::create_dir_all(top.join("home")).unwrap();
        Scene { base: top.join("lists"), home: dirs::text(&top.join("home")), tells, more: Vec::new(), stops: Vec::new() }
    }

    pub fn at(&self, p: &str) -> String {
        format!("{}/{p}", self.home).trim_end_matches('/').into()
    }

    pub fn file(&self, p: &str) {
        self.put(p, b"12345");
    }

    pub fn put(&self, p: &str, what: &[u8]) {
        fs::create_dir_all(dirs::above(&self.at(p))).unwrap();
        fs::write(self.at(p), what).unwrap();
    }

    pub fn roots(&self) -> Roots {
        let all = self.more.iter().chain([&self.home]).map(|p| Root { path: p.clone(), tells: self.tells, own: true }).collect();
        Roots { all, stops: self.stops.clone() }
    }

    pub fn walk(&self) -> Walk {
        Walk::new(self.roots())
    }

    pub fn list(&self) {
        index::write(&self.base, self.roots(), || {}).unwrap();
    }

    /// Everything that is listed for a word, whether or not it is there.
    pub fn listed(&self, which: &str, word: &str) -> Vec<String> {
        let mut v = Vec::new();
        news::counted(&self.base, which, |p| {
            for l in list::lines(p.names) {
                let name = String::from_utf8_lossy(l.name);
                if name.contains(word) {
                    v.push(format!("{}/{name}", p.dir)[self.home.len() + 1..].to_string());
                }
            }
        })
        .unwrap();
        v.sort();
        v
    }

    pub fn find(&self, q: &str) -> Vec<String> {
        self.find_with(q, Want::default(), &[])
    }

    pub fn find_with(&self, q: &str, want: Want, used: &[(String, f32)]) -> Vec<String> {
        self.found(q, &want, used).files.into_iter().map(|i| i.path[self.home.len() + 1..].to_string()).collect()
    }

    pub fn found(&self, q: &str, want: &Want, used: &[(String, f32)]) -> Found {
        let ask = Ask { text: q, want, limit: 60, brief: false, used, turn: &AtomicU64::new(1), mine: 1 };
        find_in(&self.base, &ask, |_| {})
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.base.parent().unwrap());
    }
}
