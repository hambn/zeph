//! What may have changed since the launcher was last up: the folders of the
//! sidebar, the recent files and the list of all files.

use crate::item::Mode;
use crate::launcher::App;
use crate::prefs;
use crate::work::{Done, Lane};
use engine::files;
use std::time::Duration;

/// How often drives are looked through that cannot tell what changed.
pub fn every(a: &App) -> Duration {
    Duration::from_secs(match prefs::get(&a.world.set, "files.refresh") {
        "Every hour" => 3600,
        "Every day" => 86400,
        _ => 600,
    })
}

pub fn refresh(a: &mut App) {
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
    if a.world.has(Mode::Files) {
        if files::stale() {
            a.index();
        } else if files::due() {
            a.follow();
        }
    }
}
