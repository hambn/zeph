//! What was found, and the files that are at hand before anything is typed.

use engine::files::{self, Hit, Item, Place};
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

#[derive(Default)]
pub struct State {
    pub places: Vec<Place>,
    /// Files opened lately, and when.
    pub recent: Vec<(Item, u64)>,
    /// The newest thing among the downloads.
    pub download: Option<(Item, u64)>,
    pub found: Vec<Item>,
    /// What the files in `found` were found for.
    pub found_for: String,
    /// Files with what was typed in them, and what that was.
    pub inside: Vec<Hit>,
    pub inside_for: String,
    /// Counts the searches: one that is no longer the last gives up.
    pub turn: Arc<AtomicU64>,
}

impl State {
    pub fn load() -> State {
        State { places: files::places(), recent: files::recent(40), ..State::default() }
    }

    /// Nothing is searched any more.
    pub fn clear(&mut self) {
        (self.found, self.inside) = Default::default();
        self.found_for.clear();
        self.inside_for.clear();
        engine::files::renew();
    }
}
