//! What the processes of Zeph say to each other: a command goes to the
//! launcher that waits, or to the window that is open.

use crate::desk;
use crate::here::door::{self, FIGURES, LAUNCHER, WINDOW};
use crate::here::setup;

/// Say something to the launcher that waits; whether there is one.
pub fn tell(command: &str) -> bool {
    !desk::pretending() && door::send(LAUNCHER, command, "")
}

/// Whether there is one that waits.
pub fn waits() -> bool {
    !desk::pretending() && door::waits(LAUNCHER)
}

/// Whether the window of the app is open.
pub fn open() -> bool {
    !desk::pretending() && door::waits(WINDOW)
}

/// What it takes of the computer, in its own words.
pub fn told() -> Option<String> {
    door::told(FIGURES)
}

/// End the launcher that waits, and give it a moment to be gone.
pub fn quit() {
    if !desk::pretending() {
        door::end(LAUNCHER);
    }
}

/// Start the installed program, or this one, without waiting for it.
pub fn launch(command: &str, token: &str) {
    if desk::pretending() {
        return;
    }
    let program = if setup::installed() { setup::home_of_program() } else { setup::program() };
    let _ = std::thread::Builder::new().name("scope".into()).spawn(door::start(program, command, token));
}
