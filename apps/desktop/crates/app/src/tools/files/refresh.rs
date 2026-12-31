//! What may have changed since the launcher was last up: the folders of the
//! sidebar, the recent files and the list of all files.

use crate::item::Mode;
use crate::launcher::App;
use crate::prefs;
use crate::desk;
use crate::work::{Done, Lane};
use engine::files;
use std::time::{Duration, Instant};

/// So long after the start other programs have started too.
const FIRST: Duration = Duration::from_secs(30);

/// How often drives are looked through that cannot tell what changed.
pub fn every(a: &App) -> Duration {
    Duration::from_secs(match prefs::get(&a.world.set, "files.refresh") {
        "Every hour" => 3600,
        "Every day" => 86400,
        _ => 600,
    })
}

impl App {
    /// Look for new files now and then while nobody sees the launcher, so that
    /// all is there when somebody does. Gives after how many milliseconds to
    /// come back.
    pub fn keep_ready(&mut self, unseen: bool) -> Option<u32> {
        // One that does not stay has better things to do in its last seconds.
        let on = self.world.has(Mode::Files) && prefs::get(&self.world.set, "files.refresh") != "Only while in use";
        if !unseen || !on || !self.world.stays() || desk::pretending() {
            return None;
        }
        // Respect the user's idle memory cap: do not spawn background workers
        // while closed if an idle RAM cap is active and background OCR isn't
        // explicitly opted in.
        let idle_capped = prefs::memory_bytes(&self.world.set, "memory.idle").is_some();
        if idle_capped && prefs::get(&self.world.set, "files.ocr_when") != "Always in background" {
            return None;
        }
        let now = Instant::now();
        let next = *self.tools.files.next.get_or_insert(now + FIRST);
        if now < next {
            return Some((next - now).as_millis() as u32 + 1);
        }
        self.tools.files.next = Some(now + every(self));
        if !sys::on_battery() {
            if files::stale() {
                self.index();
            } else {
                // What takes long is not done more often than that.
                self.follow_background(every(self).max(Duration::from_secs(3600)));
            }
        }
        Some(every(self).as_millis() as u32)
    }
}

/// Lightweight refresh of recent files & places (no disk walk, no OCR).
pub fn refresh_recent(a: &mut App) {
    a.kit.work.run(Lane::Slow, || {
        let (places, recent) = (files::places(), files::recent(40));
        let download = places.iter().find(|p| p.icon == "folder-download").and_then(|p| files::newest(&p.path));
        Some(Box::new(move |a: &mut App| {
            let f = &mut a.tools.files;
            let new = f.places != places || f.recent != recent || f.download != download;
            (f.places, f.recent, f.download) = (places, recent, download);
            if new && matches!(a.mode, Mode::Files | Mode::Home) && a.field.text.is_empty() {
                a.rebuild(true);
            }
        }) as Done)
    });
}

/// Start the isolated background indexer/OCR worker only when Files is
/// actually entered or searched (never just from pressing Meta on Home).
pub fn refresh_index(a: &mut App) {
    if a.world.has(Mode::Files) {
        if files::stale() {
            a.index();
        } else if files::due() {
            a.follow(every(a));
        }
    }
}
