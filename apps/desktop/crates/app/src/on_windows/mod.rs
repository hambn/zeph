//! What Zeph does its own way on Windows: how its processes reach each other,
//! how it is installed, and the launchers it finds there.

pub mod door;
mod farewell;
pub mod rivals;
pub mod setup;
pub use platform::windows::Client;

use crate::run::fail;
use crate::rivals::{OPEN, ours};
use door::Door;
use host::{Shape, Sizing};
use sys::windows::{Handle, wide};
use platform::windows::{client, shortcuts};

/// Whether windows get their edges, corners and shadow from the desktop.
pub const FRAMED: bool = true;
/// Whether keys that work anywhere need the launcher in the background.
pub const KEYS_NEED_IT: bool = true;

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn AttachConsole(pid: u32) -> i32;
    fn GetStdHandle(which: u32) -> Handle;
    fn SetStdHandle(which: u32, h: Handle) -> i32;
    fn CreateFileW(name: *const u16, access: u32, share: u32, security: usize, how: u32, flags: u32, like: Handle) -> Handle;
}

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn MessageBoxW(over: Handle, text: *const u16, title: *const u16, kind: u32) -> i32;
}

/// Whether an open window can go on in a newer version. Here a program that
/// runs cannot be replaced, so the installer closes the window and opens it.
pub const GOES_ON: bool = false;

/// The desktop, for the launcher or for the window of the app.
pub fn connect(window: bool) -> Client {
    client::call_it(if window { setup::APP } else { setup::LAUNCHER });
    let mut c = Client::connect().unwrap_or_else(|e| fail(format!("cannot reach the desktop: {e}")));
    c.window = window.then_some(("Zeph", "Zeph"));
    if !window {
        setup::clear_old();
    }
    c
}

pub fn go_on(_: &mut Client, _state: &str) -> bool {
    false
}

pub fn resume(_left: &str, _sizing: Sizing) -> Option<(Client, String)> {
    None
}

/// What the desktop should know of the window before it is drawn: whether it
/// is dark, and where the button is that fills the screen.
pub fn describe(host: &mut Client, dark: bool, larger: Shape) {
    host.dark = dark;
    host.maximize_at(larger);
}

/// Hold the keys that were chosen, as Windows calls nobody by itself.
pub fn hold_keys(to: &Door) {
    let program = ours(OPEN).program;
    let mine = shortcuts::chosen().into_iter().filter(|(a, _)| a.program == program);
    let says = |id: &str| if id == OPEN { "toggle".to_string() } else { format!("show {id}") };
    client::keys::hold(to.inner(), mine.map(|(a, c)| (c, says(&a.action))).collect());
}

/// Say why it cannot go on, as nobody sees where else it is written.
pub fn complain(why: &str) {
    unsafe { MessageBoxW(0, wide(why).as_ptr(), wide("Zeph").as_ptr(), 0x10) };
}

/// Write to the console this was started from, if there is one: Windows gives
/// a program with windows none by itself.
fn speak() {
    unsafe {
        if AttachConsole(u32::MAX) == 0 {
            return;
        }
        for which in [-11i32 as u32, -12i32 as u32] {
            if matches!(GetStdHandle(which), 0 | -1) {
                SetStdHandle(which, CreateFileW(wide("CONOUT$").as_ptr(), 0xc000_0000, 3, 0, 3, 0, 0));
            }
        }
    }
}

/// Commands that only make sense here. Whether this was one.
pub fn command(first: &str, args: &[String]) -> bool {
    if !matches!(first, "toggle" | "show" | "hide" | "quit" | "daemon" | "settings") {
        speak();
    }
    match first {
        // For the installer: end all that runs, before files are changed.
        "end" => door::end_all(),
        // For the installer, which takes the program away itself.
        "clean" => {
            door::end_all();
            setup::take_out();
            setup::clear_old();
            setup::erase();
        }
        "remove" => {
            door::end_all();
            setup::remove();
        }
        // For the list of applications in the settings of Windows, which asks nothing itself. `quiet` is for programs that remove others.
        "uninstall" if args.get(1).is_some_and(|a| a == "quiet") => {
            farewell::uninstall();
            setup::sweep();
        }
        "uninstall" => farewell::ask(),
        _ => return false,
    }
    true
}

/// The desktop went away, and with it the session.
pub fn restart(door: &Door) -> ! {
    door.shut();
    std::process::exit(1)
}
