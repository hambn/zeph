//! What is done as the launcher comes up, and after it has gone.

use super::{App, Listing, Over};
use super::view::Cell;
use crate::{tools, load};
use crate::item::{Icon, Mode};
use host::{Clip, Host};
use std::sync::atomic::Ordering;

impl App {
    /// Get ready to be seen, starting in `mode`.
    pub fn open(&mut self, mode: Mode, host: &mut dyn Host) {
        self.world.opened += 1;
        load::opened(Mode::Home);
        self.freshen();
        self.set_blurs(host.blurs());
        self.world.look_at_apps();
        self.tools.windows.open = host.windows();
        self.want_hide = false;
        self.tools.windows.taken.clear();
        self.menu.over = Over::None;
        self.menu.shade = Over::None;
        self.menu.grow.jump(0.0);
        self.say = None;
        self.viewer = None;
        self.pointer.at = None;
        self.pointer.moved = false;
        self.first = true;
        self.last_frame = None;
        match self.left_in(mode) {
            Some(l) => self.resume(l),
            None => self.enter(if mode == Mode::Help || self.world.has(mode) { mode } else { Mode::Home }),
        }
        self.height.jump(self.height.to);
        // What may have changed while nobody looked, checked after the window is up.
        tools::ALL.iter().for_each(|f| f.shown(self));
    }

    /// Free everything quick to remake so an idle daemon stays minimal in RAM.
    pub fn close(&mut self) {
        self.tools.files.turn.fetch_add(1, Ordering::Relaxed);
        // Stop any background indexing/OCR workers that should not run while closed.
        let idle_capped = crate::prefs::memory_bytes(&self.world.set, "memory.idle").is_some();
        let bg_ocr = crate::prefs::get(&self.world.set, "files.ocr_when") == "Always in background";
        let only_in_use = crate::prefs::get(&self.world.set, "files.refresh") == "Only while in use";
        if only_in_use || !bg_ocr || idle_capped {
            crate::run::worker::stop_index();
        }
        crate::run::worker::stop_ocr();
        if !self.tools.stt.direct_active() {
            crate::run::worker::stop_stt();
        }

        self.field.set("");
        self.mode = Mode::Home;
        self.picks.clear();
        self.viewer = None;
        self.pointer.let_go();
        self.list = Listing::default();
        self.hero = None;
        self.details = None;
        self.tabs = Vec::new();
        self.openers = Vec::new();
        self.tools.files.clear();
        self.pointer.hits = Vec::new();
        self.pointer.doings = Vec::new();
        self.browser = None;
        self.facts = None;
        self.reader.forget();
        self.back = None;
        // Drop large raw clipboard images from RAM once saved in Clipboard history.
        if self.world.has(Mode::Clipboard) && matches!(self.world.clip, Some(Clip::Image(..))) {
            self.world.clip = None;
        }
        // What a tool is to carry on with stays.
        let left = self.left.as_ref().and_then(|l| l.mode);
        tools::ALL.iter().filter(|f| Some(f.about().mode) != left).for_each(|f| f.forget(self));
        self.extensions.listed = None;
        self.world.unload_apps();
        self.kit.pics.trim(0);
        self.kit.fonts.release();
        self.kit.painted.forget();
        self.kit.work.retire();
        if !self.tools.stt.direct_active() {
            crate::models::hub().clear();
        }
        sys::trim_memory();
    }

    /// Have the first frame's pictures at hand before they are needed.
    pub fn warm(&mut self) {
        self.load_panels();
        self.mode = Mode::Home;
        self.field.set("");
        self.rebuild(false);
        self.kit.pics.begin(true);
        for r in 0..self.list.rows.len() {
            if let Icon::Theme(n) | Icon::File(_, n) = self.list.rows[r].icon.clone() {
                let s = match self.list.spots.get(r).map(|s| s.kind) {
                    Some(Cell::Tile) => self.list.parts.icon,
                    Some(Cell::Card) => 36.0,
                    _ => 28.0,
                };
                self.kit.pics.icon(&n, (s * self.scale) as usize);
            }
        }
    }
}
