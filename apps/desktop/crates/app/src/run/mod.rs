//! The commands, the launcher that waits in the background and the window of
//! the app.

mod config;
mod daemon;
mod talk;
mod window;
pub mod worker;
pub mod recording;
pub use talk::{launch, open, quit, tell, told, waits};

use crate::here::{self, door, setup};
use crate::item::MODES;
use paint::text::Fonts;
use std::fmt::Display;

const HELP: &str = "\
Zeph, a launcher, search and set of quick tools.

  zeph                 show or hide it
  zeph show [MODE [TEXT]]
                       show it, in a mode and with a text if you name them
  zeph hide            hide it
  zeph dictate         start microphone dictation; repeat to copy and close
  zeph settings [PAGE] set it up, change how it works, update it
  zeph config [files]  print everything that can be set, as a file of settings
                       with what each can be, or where these files are
  zeph daemon          wait in the background, without showing
  zeph quit            end the background process
  zeph setup           add it to the applications and start it at login
  zeph remove          undo that, and give back every key it took

Without a command, a copy that is not installed opens its settings, from where
it can be installed.
";

pub fn main(args: &[String]) {
    let first = args.first().map(String::as_str).unwrap_or(if setup::at_home() { "toggle" } else { "settings" });
    if here::command(first, args) {
        return;
    }
    match first {
        "worker" => worker::main(args.get(1..).unwrap_or_default()),
        "toggle" | "hide" | "quit" | "daemon" | "dictate" => launcher(first),
        "show" => {
            // A line of its own ends what is said.
            let text = args.get(2..).unwrap_or_default().join(" ").replace('\n', " ");
            launcher(format!("show {} {text}", args.get(1).map(|s| s.to_lowercase()).unwrap_or_default()).trim_end());
        }
        "settings" => {
            if setup::lost() {
                // If it fails, the window offers to install.
                set_up();
            }
            window::open(&args.get(1..).unwrap_or_default().join(" "));
        }
        // Only a version before this one says that, in its own process.
        "go-on" => window::resume(args.get(1).map_or("", String::as_str)),
        "setup" => {
            if !set_up() {
                std::process::exit(1);
            }
        }
        "remove" => {
            talk::quit();
            if !setup::remove() {
                std::process::exit(1);
            }
        }
        "config" => {
            let s = engine::settings::Settings::load();
            print!("{}", if args.get(1).is_some_and(|a| a == "files") { config::files(&s) } else { config::all(&s) });
            if let Some(w) = s.wrong() {
                eprintln!("zeph: there is a mistake in {w}");
                std::process::exit(1);
            }
        }
        "version" | "--version" | "-V" => println!("zeph {}", crate::update::VERSION),
        _ => {
            print!("{HELP}\nModes: {}\n", MODES.iter().map(|m| m.id()).collect::<Vec<_>>().join(", "));
            std::process::exit(if matches!(first, "help" | "--help" | "-h") { 0 } else { 2 });
        }
    }
}

/// Install, and have the new program take the place of the one that waits, and
/// an open window go on in it.
fn set_up() -> bool {
    let Some(program) = setup::setup() else { return false };
    engine::net::releases::clear();
    talk::quit();
    // Nobody uses them now.
    engine::folders::settle();
    door::start(program, "daemon", "")();
    door::send(door::WINDOW, window::RENEWED, "");
    true
}

/// Have the launcher that waits do this, or become the one that does.
fn launcher(command: &str) {
    if command == "daemon" && waits() {
        return eprintln!("zeph is already running");
    }
    if command != "daemon" && door::send(door::LAUNCHER, command, &door::token()) {
        return;
    }
    match command {
        "hide" | "quit" => {}
        "daemon" => daemon::run(None),
        c => daemon::run(Some(c)),
    }
}

/// Say why it cannot go on, and end.
pub fn fail(why: impl Display) -> ! {
    let why = format!("zeph: {why}");
    eprintln!("{why}");
    here::complain(&why);
    std::process::exit(1)
}

fn fonts() -> Fonts {
    Fonts::load(None).unwrap_or_else(|| fail("found no font to write with"))
}
