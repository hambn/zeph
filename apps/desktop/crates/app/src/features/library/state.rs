//! What the user keeps.

use crate::launcher::App;

#[derive(Default)]
pub struct State {
    /// The user's own links and texts.
    pub kept: Vec<engine::library::Kept>,
    /// A text that waits for a word to be kept under.
    pub naming: Option<String>,
}

impl App {
    /// What the user keeps under this word.
    pub fn kept(&self, word: &str) -> Option<&engine::library::Kept> {
        let w = word.to_lowercase();
        self.features.library.kept.iter().find(|k| k.word == w)
    }
}
