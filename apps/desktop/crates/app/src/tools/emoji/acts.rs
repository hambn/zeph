//! What a key or a click does.

use crate::launcher::App;

/// The skin tone for every emoji that has one.
pub fn tone(a: &mut App, t: usize) {
    a.tools.emoji.tone = t;
    a.tools.save();
    a.rebuild(true);
}
