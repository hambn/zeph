//! The copies it keeps.

use engine::clips::Clips;

#[derive(Default)]
pub struct State {
    pub clips: Clips,
    /// Keep copied pictures too.
    pub pictures: bool,
}

impl State {
    pub fn load() -> State {
        State { clips: Clips::load(), ..State::default() }
    }

    pub fn copied(&mut self, c: &host::Clip) {
        match c {
            host::Clip::Text(t) => self.clips.text(t),
            host::Clip::Files(f) => self.clips.files(f),
            host::Clip::Image(..) if !self.pictures => return,
            host::Clip::Image(d, _) => self.clips.image(d),
        };
        self.clips.save();
    }
}
