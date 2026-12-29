//! Searching every file for what is typed.

use crate::item::Mode;
use crate::launcher::App;
use crate::launcher::filters::Filter;
use crate::prefs;
use crate::work::{Done, Lane};
use engine::files;
use std::sync::atomic::Ordering;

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

impl App {
    /// Search all files for what is typed, without making anyone wait.
    pub fn find_files(&mut self) {
        let q = self.field.text.trim().to_string();
        let want = wanted(self);
        let here = self.mode == Mode::Files || (self.mode == Mode::Home && self.world.has(Mode::Files) && prefs::on(&self.world.set, "files.home"));
        let wants = here && (q.chars().count() >= 2 || want.any());
        let mine = self.tools.files.turn.fetch_add(1, Ordering::Relaxed) + 1;
        if !wants {
            self.tools.files.found.clear();
            self.tools.files.found_for.clear();
            return;
        }
        // What came while the launcher is open. Searches again only when
        // something did.
        if files::due() {
            self.follow();
        }
        let turn = self.tools.files.turn.clone();
        let limit = if self.mode == Mode::Files { 60 } else { 12 };
        self.kit.work.run(Lane::Find, move || {
            if turn.load(Ordering::Relaxed) != mine {
                return None;
            }
            let v = files::find(&q, &want, limit, &turn, mine);
            Some(Box::new(move |a: &mut App| {
                if a.tools.files.turn.load(Ordering::Relaxed) == mine {
                    a.tools.files.found = v;
                    a.tools.files.found_for = q;
                    a.rebuild(true);
                }
            }) as Done)
        });
    }
}
