//! How the processes of Zeph reach each other here: through a window of each
//! that is never seen.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use platform::windows::client::{Client, door};
pub use platform::windows::client::door::{end, told, waits};
use platform::windows::from_folder;

/// The launcher listens for commands here.
pub const LAUNCHER: &str = platform::windows::system::LAUNCHER;
/// It tells here what it takes of the computer, to whoever asks.
pub const FIGURES: &str = "Zeph.Figures";
/// The window listens here.
pub const WINDOW: &str = "Zeph.Settings.Door";

/// A place that others send to. It goes when this does.
pub struct Door(door::Door);

impl Door {
    /// From then on, whoever comes also ends the wait for events.
    pub fn open(name: &str, _host: &mut Client) -> Result<Door, String> {
        door::Door::open(name).map(Door)
    }

    pub fn inner(&self) -> &door::Door {
        &self.0
    }

    /// What came since the last time. The permission to take the focus comes
    /// by itself here.
    pub fn heard(&self) -> Vec<(String, String)> {
        self.0.heard().into_iter().map(|c| (c, String::new())).collect()
    }

    /// Give this to everyone who came to ask.
    pub fn answer(&self, text: impl Fn() -> String) {
        self.0.answer(text)
    }

    pub fn shut(&self) {
        self.0.shut()
    }
}

pub fn token() -> String {
    String::new()
}

/// Send a command to who listens there; whether anyone does.
pub fn send(to: &str, command: &str, _token: &str) -> bool {
    door::send(to, command)
}

/// Have every process of Zeph end, and wait until they are gone.
pub fn end_all() {
    end(LAUNCHER);
    end(WINDOW);
    // One that an administrator started, or in another session, hears nothing.
    let program = super::setup::home_of_program();
    let left = || program.parent().map(|d| from_folder(&d.to_string_lossy())).unwrap_or_default();
    for pid in left() {
        sys::end_process(pid, true);
    }
    for _ in 0..20 {
        if left().is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Start the launcher from this program, or have it say something to the one
/// that waits.
pub fn start(program: PathBuf, command: &str, _token: &str) -> impl FnOnce() + Send + 'static {
    let mut c = Command::new(program);
    c.arg(command).current_dir(engine::dirs::home());
    if let Err(e) = sys::spawn_detached(&mut c) {
        eprintln!("zeph: could not start: {e}");
    }
    || ()
}
