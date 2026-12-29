//! What a key or a click does.

use crate::desk;
use crate::launcher::App;
use crate::launcher::act::ask;

/// Play, pause, skip, seek and so on, as the player itself understands it.
pub fn media(a: &mut App, id: String, what: &'static str) {
    a.want_hide = what == "Raise";
    ask(a, move || {
        let r = desk::system().media(&id, what);
        // Players need a moment before they say what changed.
        std::thread::sleep(std::time::Duration::from_millis(180));
        r
    });
}

/// How loud a program is, through the sound server.
pub fn sound(a: &mut App, stream: u32, now: f64, what: &'static str) {
    ask(a, move || desk::system().sound(stream, now, what));
}
