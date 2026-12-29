//! What a key or a click does.

use crate::launcher::App;

/// The skin tone for every emoji that has one.
pub fn tone(a: &mut App, t: usize) {
    a.features.emoji.tone = t;
    a.features.save();
    a.rebuild(true);
}
