//! Zeph: a launcher, search and set of quick tools.
// No console comes up with it.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod control;
mod desk;
mod extensions;
mod help;
mod item;
mod launcher;
mod load;
mod models;
mod paper;
mod prefs;
mod rivals;
mod run;
mod tools;
mod ui;
mod update;
mod work;

// What is its own on each system, under one name.
#[cfg(target_os = "linux")]
#[path = "on_linux/mod.rs"]
mod here;
#[cfg(windows)]
#[path = "on_windows/mod.rs"]
mod here;

fn main() {
    sys::guard::begin();
    // Before anything is read.
    let _ = engine::settings::KEYS.set(engine::settings::Keys { list: prefs::is_list, ours: prefs::is_ours, says: prefs::says });
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "render") {
        return paper::main(&args[1..]);
    }

    run::main(&args);
}
