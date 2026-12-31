//! Moving in from the name before: up to 0.5.0, Zeph was called Supahelp.
//! `setup` takes over what that one kept and removes it. Only this file knows
//! the old name.

use super::door;
use crate::rivals;
use engine::dirs;
use engine::settings::Settings;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const LOGIN: &str = "autostart/supahelp.desktop";
const ENTRY: &str = "applications/supahelp.desktop";

/// The folder beside one of ours that had the old name.
fn old(ours: &Path) -> PathBuf {
    ours.with_file_name("supahelp")
}

/// What was installed: menu entries, the icon, the login entry, the word
/// people typed and the program.
fn files() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = [ENTRY, "applications/supahelp-settings.desktop", "icons/hicolor/scalable/apps/supahelp.svg"].map(|f| dirs::data_home().join(f)).into();
    v.extend([dirs::config().join(LOGIN), dirs::home().join(".local/bin/supahelp")]);
    let image = format!("Supahelp-{}.AppImage", std::env::consts::ARCH);
    v.extend(["Applications", "AppImages", "applications", ".local/bin"].map(|d| dirs::home().join(d).join(&image)));
    v
}

/// Whether it started at login, if it was installed.
pub fn at_login() -> Option<bool> {
    dirs::data_home().join(ENTRY).is_file().then(|| dirs::config().join(LOGIN).is_file())
}

/// End the launcher of that name, and take over what it kept. For before
/// anything of ours is read.
pub fn move_in() {
    door::end("supahelp.sock");
    let kept = dirs::chosen();
    // Without a file of our own, the whole folder just moves.
    if let (true, Ok(t)) = (kept.is_dir(), fs::read_to_string(old(&kept).join("settings"))) {
        let mut set = Settings::load();
        set.fill(&Settings::read(&t));
        if set.save().is_ok() {
            let _ = fs::remove_file(old(&kept).join("settings"));
        }
    }
    // Where Zeph itself had them then; `settle` takes them on from there.
    let [state, cache] = dirs::before();
    for ours in [&kept, &state, &cache] {
        carry(&old(ours), ours);
    }
    // What is left of this one was made again already.
    let _ = fs::remove_dir_all(old(&cache));
    for e in fs::read_dir(dirs::config().join("autostart")).into_iter().flatten().flatten() {
        // Launchers that it keeps from starting.
        let Ok(t) = fs::read_to_string(e.path()) else { continue };
        if t.contains("X-Supahelp-") {
            let _ = fs::write(e.path(), t.replace("X-Supahelp-", "X-Zeph-"));
        }
    }
}

/// Move a file or folder. What is there already stays, and so does what it
/// would have replaced.
fn carry(from: &Path, to: &Path) {
    let Ok(what) = from.symlink_metadata() else { return };
    // Works only on an empty folder.
    let _ = fs::remove_dir(to);
    if to.symlink_metadata().is_err() {
        if let Err(e) = fs::rename(from, to) {
            eprintln!("zeph: could not move {}: {e}", from.display());
        }
    } else if what.is_dir() && to.is_dir() {
        for e in fs::read_dir(from).into_iter().flatten().flatten() {
            carry(&e.path(), &to.join(e.file_name()));
        }
        let _ = fs::remove_dir(from);
    }
}

/// Take its keys and remove its files, once ours are in their places.
pub fn move_out() {
    let keys = if at_login().is_some() { rivals::inherit("supahelp.desktop") } else { Ok(()) };
    let mut gone = false;
    for f in files() {
        match fs::remove_file(&f) {
            Ok(()) => gone = true,
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => eprintln!("zeph: could not remove {}: {e}", f.display()),
        }
    }
    if gone {
        println!("Supahelp is called Zeph now. Your settings and history came along.\n");
    }
    if let Err(e) = keys {
        eprintln!("zeph: set these keys again in its settings: {e}\n");
    }
    let [state, _] = dirs::before();
    for d in [dirs::chosen(), state].map(|d| old(&d)).iter().filter(|d| d.exists()) {
        println!("Zeph had some of its own already, so a part of the old ones stays in {}\n", dirs::short(&d.to_string_lossy()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn carries_without_replacing() {
        let top = std::env::temp_dir().join(format!("zeph-carry-{}", std::process::id()));
        let (from, to) = (top.join("a"), top.join("b"));
        for (f, t) in [("a/clips/1", "old"), ("a/clips/2", "old"), ("a/usage", "old"), ("b/clips/2", "new")] {
            fs::create_dir_all(top.join(f).parent().unwrap()).unwrap();
            fs::write(top.join(f), t).unwrap();
        }
        fs::create_dir_all(to.join("usage")).unwrap();
        carry(&from, &to);
        let read = |f: &str| fs::read_to_string(top.join(f)).unwrap_or_default();
        assert_eq!(["b/clips/1", "b/clips/2", "b/usage", "a/clips/2"].map(read), ["old", "new", "old", "old"]);
        assert!(!from.join("usage").exists() && !from.join("clips/1").exists());
        fs::remove_file(from.join("clips/2")).unwrap();
        carry(&from, &to);
        assert!(!from.exists());
        fs::remove_dir_all(top).unwrap();
    }
}
