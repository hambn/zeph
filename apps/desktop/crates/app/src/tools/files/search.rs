//! Searching every file for what is typed.

use crate::item::{Mode, Row};
use crate::launcher::App;
use crate::launcher::filters::Filter;
use crate::models::ON;
use crate::prefs;
use crate::tools::files::list::walked;
use crate::tools::files::refresh;
use crate::work::{Done, Lane};
use engine::files::{self, Found, Hit};
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Fewer rows than this are little for the first page.
const FEW: usize = 8;
/// So many times 20 ms have to go by before files are read.
const PAUSE: usize = 12;

/// What the files have to be like.
fn wanted(a: &App) -> files::Want {
    let mut w = files::Want::default();
    if a.mode == Mode::Files {
        w.kind = engine::kinds::Kind::ALL.get(a.tab.wrapping_sub(1)).copied();
    }
    for f in &a.filters {
        match f {
            Filter::Ext(e) => w.ends.push(e.clone()),
            Filter::In(p) => w.under = Some(p.trim_end_matches('/').to_string()),
            Filter::Since(_, d) => w.days = Some(*d),
            Filter::Over(n) => w.over = Some(*n),
            Filter::Under(n) => w.below = Some(*n),
            _ => {}
        }
    }
    w
}

/// What was opened here or elsewhere, and how much that counts, up to 1.
fn used(a: &App) -> Vec<(String, f32)> {
    let (now, usage) = (engine::time::now(), &a.world.usage);
    let here = usage.keys("file:").map(|p| (p.to_string(), usage.boost(&format!("file:{p}"), now) / 0.7));
    let mut v: Vec<(String, f32)> = here.collect();
    let known: HashSet<&str> = usage.keys("file:").collect();
    v.extend(a.tools.files.recent.iter().filter(|r| !known.contains(r.0.path.as_str())).map(|r| (r.0.path.clone(), 0.3)));
    v
}

impl App {
    /// Search all files for what is typed, without making anyone wait.
    pub fn find_files(&mut self) {
        let q = self.field.text.trim().to_string();
        let want = wanted(self);
        let here = self.mode == Mode::Files || (self.mode == Mode::Home && self.world.has(Mode::Files) && prefs::on(&self.world.set, "files.home"));
        let wants = here && (q.chars().count() >= 2 || want.any());
        let mine = self.tools.files.turn.fetch_add(1, Ordering::Relaxed) + 1;
        if !wants {
            self.tools.files.clear();
            return;
        }
        // Build or catch up the index on demand when files are actually searched.
        if files::stale() {
            self.index();
        } else if files::due() {
            self.follow(refresh::every(self));
        }
        let turn = self.tools.files.turn.clone();
        let brief = self.mode != Mode::Files;
        let used = used(self);
        let (tx, wake) = self.kit.work.sender();
        self.kit.work.run(Lane::Find, move || {
            if turn.load(Ordering::Relaxed) != mine {
                return None;
            }
            let found = |v: Found| {
                let q = q.clone();
                Box::new(move |a: &mut App| {
                    let f = &mut a.tools.files;
                    if f.turn.load(Ordering::Relaxed) == mine && (f.found_for != q || f.found != v) {
                        (f.found, f.found_for) = (v, q);
                        a.rebuild(true);
                    }
                }) as Done
            };
            let ask = files::Ask { text: &q, want: &want, limit: if brief { 12 } else { 60 }, brief, used: &used, turn: &turn, mine };
            let v = files::find(&ask, |v| {
                let _ = tx.send(found(v));
                wake();
            });
            let done = found(v);
            Some(Box::new(move |a: &mut App| {
                done(a);
                a.look_inside(mine);
            }) as Done)
        });
    }

    /// The names were found: go on with what is in the files, when the words
    /// stay for a moment.
    fn look_inside(&mut self, mine: u64) {
        let turn = self.tools.files.turn.clone();
        let q = self.field.text.trim().to_string();
        let brief = self.mode != Mode::Files;
        let inside = match prefs::get(&self.world.set, "files.inside") {
            "Never" => false,
            "Only in Files" => !brief,
            _ => true,
        };
        // Text in pictures was read before, so finding it is no work.
        let on = inside || (crate::models::ocr_enabled(&self.world.set) && prefs::on(&self.world.set, ON));
        // On the first page only when that found little, as somebody who
        // starts a program is not after files.
        let little = || self.list.rows.len() < FEW + self.tools.files.inside.len() && self.extension(&self.field.text).is_none() && !q.starts_with('$') && walked(&q).is_none();
        if turn.load(Ordering::Relaxed) != mine || !on || brief && !little() {
            return;
        }
        let (want, used) = (wanted(self), used(self));
        let (tx, wake) = self.kit.work.sender();
        self.kit.work.run(Lane::Inside, move || {
            for _ in 0..PAUSE {
                if turn.load(Ordering::Relaxed) != mine {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let found = |v: Vec<Hit>| {
                let q = q.clone();
                Box::new(move |a: &mut App| {
                    let f = &mut a.tools.files;
                    if f.turn.load(Ordering::Relaxed) == mine && (f.inside_for != q || f.inside != v) {
                        (f.inside, f.inside_for) = (v, q);
                        a.rebuild(true);
                    }
                }) as Done
            };
            let ask = files::Ask { text: &q, want: &want, limit: if brief { 5 } else { 30 }, brief, used: &used, turn: &turn, mine };
            let v = if inside {
                files::inside(&ask, |v| {
                    let _ = tx.send(found(v));
                    wake();
                })
            } else {
                files::seen(&ask)
            };
            Some(found(v))
        });
    }

    /// Which place in a file the search found, when it is there for that.
    pub fn place_in(&self, r: &Row) -> Option<usize> {
        let f = &self.tools.files;
        f.inside.iter().find(|h| r.note == h.line && r.id.strip_prefix("file:") == Some(&h.item.path)).map(|h| h.at)
    }
}
