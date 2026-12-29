//! What Zeph does its own way on Linux: how its processes reach each other,
//! how it is installed, and the launchers it finds there.

mod before;
pub mod door;
pub mod rivals;
pub mod setup;
pub use platform::linux::client::Client;

use crate::run::fail;
use door::Door;
use host::{Shape, Sizing};
use platform::linux::client::HANDOVER;
use std::io::{Read, Seek, Write};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// The title of the window of the app, and its name for the desktop.
const WINDOW: (&str, &str) = ("Zeph", "zeph-settings");

/// Whether windows get their edges, corners and shadow from the desktop.
pub const FRAMED: bool = false;
/// Whether keys that work anywhere need the launcher in the background.
pub const KEYS_NEED_IT: bool = false;

/// Whether an open window can go on in a newer version.
pub const GOES_ON: bool = true;

/// The desktop, for the launcher or for the window of the app.
pub fn connect(window: bool) -> Client {
    let mut c = Client::connect().unwrap_or_else(|e| fail(format!("cannot reach the Wayland desktop: {e}")));
    c.window = window.then_some(WINDOW);
    c
}

/// Have the installed program take the place of this one and go on with the
/// window, where `state` says it was. It comes back only if that did not work,
/// with whether the window was lost on the way.
pub fn go_on(host: &mut Client, state: &str) -> bool {
    let program = setup::home_of_program();
    // This also shows that the new program runs at all.
    let Ok(o) = Command::new(&program).arg("go-on").stdin(Stdio::null()).stderr(Stdio::null()).output() else { return false };
    if String::from_utf8_lossy(&o.stdout).trim() != HANDOVER {
        // It runs, but knows another way or none. It opens a window of its own.
        return matches!(o.status.code(), Some(0 | 2));
    }
    let Some(words) = host.leave() else { return true };
    let left = sys::shared_memory(0).and_then(|fd| {
        let mut f = std::fs::File::from(fd);
        write!(f, "{words}\n{state}")?;
        f.rewind()?;
        sys::pass_on(f.as_raw_fd())?;
        Ok(f)
    });
    if let Ok(f) = left {
        let e = Command::new(program).args(["go-on", &f.as_raw_fd().to_string()]).exec();
        eprintln!("zeph: could not go on in the new version: {e}");
    }
    true
}

/// The window that the version before left here, and where it was.
pub fn resume(left: &str, sizing: Sizing) -> Option<(Client, String)> {
    let mut text = String::new();
    std::fs::File::from(sys::take_over(left.parse().ok()?).ok()?).read_to_string(&mut text).ok()?;
    let (words, state) = text.split_once('\n')?;
    let mut c = Client::resume(words, sizing).inspect_err(|e| eprintln!("zeph: {e}")).ok()?;
    c.window = Some(WINDOW);
    Some((c, state.to_string()))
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
        "go-on" if args.len() == 1 => println!("{HANDOVER}"),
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
    door.shut();
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(500));
        if Client::connect().is_ok() {
            if let Ok(me) = std::env::current_exe() {
                let _ = Command::new(me).arg("daemon").exec();
            }
            break;
        }
    }
    std::process::exit(1)
}
