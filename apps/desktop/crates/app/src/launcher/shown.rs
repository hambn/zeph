//! What is done as the launcher comes up, and after it has gone.

use super::{App, Over};
use super::view::Cell;
use crate::{features, load};
use crate::item::{Icon, Mode};
use engine::apps;
use host::Host;
use std::sync::atomic::Ordering;
use std::time::Instant;

impl App {
    /// Get ready to be seen, starting in `mode`.
    pub fn open(&mut self, mode: Mode, host: &mut dyn Host) {
        self.shown_at = Instant::now();
        self.opened += 1;
        load::opened(Mode::Home);
        self.freshen();
        self.set_blurs(host.blurs());
        if apps::stamp() != self.stamp {
            self.load_apps();
        }
        self.windows = host.windows();
        self.want_hide = false;
        self.features.windows.taken.clear();
        self.over = Over::None;
        self.shade = Over::None;
        self.menu.jump(0.0);
        self.say = None;
        self.mouse = None;
        self.mouse_moved = false;
        self.first = true;
        self.last_frame = None;
        self.enter(if mode == Mode::Help || self.has(mode) { mode } else { Mode::Home });
        self.height.jump(self.height.to);
        // What may have changed while nobody looked, checked after the window is up.
        features::ALL.iter().for_each(|f| f.shown(self));
    }

    /// Free what is quick to make again.
    pub fn close(&mut self) {
        self.turn.fetch_add(1, Ordering::Relaxed);
        self.field.set("");
        self.mode = Mode::Home;
        self.rebuild(false);
        self.found = Vec::new();
        self.hits = Vec::new();
        self.browser = None;
        self.facts = None;
        self.reader.forget();
        features::ALL.iter().for_each(|f| f.forget(self));
        self.features.extensions.listed = None;
        self.kit.pics.trim(0);
        self.kit.fonts.release();
        self.warm();
    }

    /// Have the first frame's pictures at hand before they are needed.
    pub fn warm(&mut self) {
        self.load_panels();
        self.mode = Mode::Home;
        self.field.set("");
        self.rebuild(false);
        self.kit.pics.begin(true);
        for r in 0..self.rows.len() {
            if let Icon::Theme(n) | Icon::File(_, n) = self.rows[r].icon.clone() {
                let s = match self.spots.get(r).map(|s| s.kind) {
                    Some(Cell::Tile) => self.parts.icon,
                    Some(Cell::Card) => 36.0,
                    _ => 28.0,
                };
                self.kit.pics.icon(&n, (s * self.scale) as usize);
            }
        }
    }
}
