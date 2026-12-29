//! What a key or a click does.

use crate::item::Mode;
use crate::launcher::App;

/// Keep words under a name, or drop them.
pub fn shelve(a: &mut App, word: String, text: Option<String>) {
    a.features.library.naming = None;
    match engine::library::set(&word, text.as_deref()) {
        Ok(()) => a.tell(if text.is_some() { format!("Kept as “{}”", engine::library::word(&word)) } else { "Dropped".into() }),
        Err(e) => a.tell(format!("Could not keep it: {e}")),
    }
    a.features.library.kept = engine::library::load();
    if text.is_some() {
        a.field.set("");
    }
    a.changed();
}

/// Ask for the name of something to keep.
pub fn name(a: &mut App, text: String) {
    a.enter(Mode::Library);
    a.features.library.naming = Some(text);
    a.rebuild(true);
}
