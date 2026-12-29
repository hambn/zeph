//! What Zeph does its own way on Linux: how its processes reach each other,
//! how it is installed, and the launchers it finds there.

mod before;
pub mod door;
pub mod rivals;
pub mod setup;
pub use platform::linux::client::Client;

use crate::run::fail;
use door::Door;
use host::Shape;
use std::path::Path;
use std::time::Duration;

/// Whether windows get their edges, corners and shadow from the desktop.
pub const FRAMED: bool = false;
/// Whether keys that work anywhere need the launcher in the background.
pub const KEYS_NEED_IT: bool = false;

/// The desktop, for the launcher or for the window of the app.
pub fn connect(window: bool) -> Client {
    let mut c = Client::connect().unwrap_or_else(|e| fail(format!("cannot reach the Wayland desktop: {e}")));
    c.window = window.then_some(("Zeph", "zeph-settings"));
    c
}

/// What the desktop should know of the window before it is drawn: whether it
/// is dark, and where the button is that fills the screen.
pub fn describe(_: &mut Client, _dark: bool, _larger: Shape) {}

/// The desktop calls the program for its keys, so there is nothing to hold.
pub fn hold_keys(_: &Door) {}

/// Say why it cannot go on. Whoever started it reads that where it ran.
pub fn complain(_why: &str) {}

/// Commands that only make sense here. Whether this was one.
pub fn command(first: &str, args: &[String]) -> bool {
    match first {
        "appimage-entry" => print!("{}", setup::entry_inside()),
        "package-entries" => setup::write_entries(Path::new(args.get(1).map_or(".", String::as_str))).unwrap_or_else(|e| fail(format!("could not write the entries: {e}"))),
        "--appimage-offset" if setup::appimage() => println!("{}", setup::offset()),
        "--appimage-extract" if setup::appimage() => setup::unpack().unwrap_or_else(|e| fail(format!("could not unpack: {e}"))),
        _ => return false,
    }
    true
}

/// The compositor went away. If it comes back, start afresh; else end.
pub fn restart(door: &Door) -> ! {
    use std::os::unix::process::CommandExt;
    door.shut();
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(500));
        if Client::connect().is_ok() {
            if let Ok(me) = std::env::current_exe() {
                let _ = std::process::Command::new(me).arg("daemon").exec();
            }
            break;
        }
    }
    std::process::exit(1)
}
