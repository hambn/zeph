//! The copies it keeps.

use engine::clips::Clips;
use std::collections::HashSet;

#[derive(Default)]
pub struct State {
    pub clips: Clips,
    /// Keep copied pictures too.
    pub pictures: bool,
    /// Run OCR on copied pictures and files for searchable clipboard history.
    pub ocr: bool,
    /// Clip IDs already queued for OCR in this session.
    pub attempted: HashSet<u64>,
}

impl State {
    pub fn load() -> State {
        State { clips: Clips::load(), ocr: true, ..State::default() }
    }

    /// Record a new clip and return its id if stored.
    pub fn copied(&mut self, c: &host::Clip) -> Option<u64> {
        let id = match c {
            host::Clip::Text(t) => self.clips.text(t),
            host::Clip::Files(f) => self.clips.files(f),
            host::Clip::Image(..) if !self.pictures => return None,
            host::Clip::Image(d, _) => self.clips.image(d),
        };
        self.clips.save();
        (id != 0).then_some(id)
    }
}
