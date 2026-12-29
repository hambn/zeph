//! Which keys Zeph has on Windows. Windows keeps no list of them, so it is
//! here: ours in a file, and those that Windows has from the start.

use crate::windows::client::{door, keys::is_taken};
use engine::dirs;
use host::keys::{ALT, Action, CTRL, Code, META, META_ALONE, SHIFT, Shortcuts, only_held};
use std::path::PathBuf;

/// The name of Windows among the programs that have keys.
const WINDOWS: &str = "windows";

const ESC: Code = 0x0100_0000;
const TAB: Code = 0x0100_0001;

/// What the keys of Windows do that somebody could want for Zeph.
const THEIRS: &[(&str, &str, &[Code])] = &[
    ("start", "Start menu", &[META_ALONE, CTRL | ESC]),
    ("search", "Windows Search", &[META | 'S' as Code, META | 'Q' as Code]),
    ("clipboard", "Clipboard history", &[META | 'V' as Code]),
    ("emoji", "Emoji panel", &[META | '.' as Code, META | ';' as Code]),
    ("explorer", "File Explorer", &[META | 'E' as Code]),
    ("run", "Run", &[META | 'R' as Code]),
    ("settings", "Settings", &[META | 'I' as Code]),
    ("quick", "Quick settings", &[META | 'A' as Code]),
    ("notifications", "Notifications", &[META | 'N' as Code]),
    ("widgets", "Widgets", &[META | 'W' as Code]),
    ("copilot", "Copilot", &[META | 'C' as Code]),
    ("desktop", "Show the desktop", &[META | 'D' as Code, META | ',' as Code]),
    ("minimize", "Minimize all windows", &[META | 'M' as Code]),
    ("tasks", "Task view", &[META | TAB]),
    ("layout", "Next keyboard layout", &[META | 0x20, META | SHIFT | 0x20]),
    ("snap", "Snap layouts", &[META | 'Z' as Code]),
    ("game", "Game Bar", &[META | 'G' as Code]),
    ("cast", "Cast", &[META | 'K' as Code]),
    ("project", "Project", &[META | 'P' as Code]),
    ("voice", "Voice typing", &[META | 'H' as Code]),
    ("feedback", "Feedback Hub", &[META | 'F' as Code]),
    ("quick-link", "The menu behind the Start button", &[META | 'X' as Code]),
    ("tray", "The corner of the taskbar", &[META | 'B' as Code]),
    ("screenshot", "Snipping Tool", &[META | SHIFT | 'S' as Code]),
    ("switch", "Switch windows", &[ALT | TAB]),
    ("window-menu", "The menu of a window", &[ALT | 0x20]),
    ("close", "Close a window", &[ALT | 0x0100_0033]),
    ("task-manager", "Task Manager", &[CTRL | SHIFT | ESC]),
];

/// An action of Windows by its short name.
pub fn theirs(id: &str) -> Action {
    let name = THEIRS.iter().find(|t| t.0 == id).map_or("Windows", |t| t.1);
    Action { program: WINDOWS.into(), action: id.into(), program_name: "Windows".into(), action_name: name.into() }
}

fn file() -> PathBuf {
    dirs::state().join("keys")
}

fn parse(t: &str) -> Vec<(Action, Code)> {
    let one = |l: &str| {
        let mut p = l.split('\t').map(String::from);
        let (c, program, action, program_name, action_name) = (p.next()?.parse().ok()?, p.next()?, p.next()?, p.next()?, p.next()?);
        Some((Action { program, action, program_name, action_name }, c))
    };
    t.lines().filter_map(one).collect()
}

/// Every key that was given to something, with what it sets off.
pub fn chosen() -> Vec<(Action, Code)> {
    parse(&std::fs::read_to_string(file()).unwrap_or_default())
}

fn same(a: &Action, b: &Action) -> bool {
    a.program == b.program && a.action == b.action
}

/// The list, and who hears that it changed.
pub struct Keys(pub &'static str);

impl Shortcuts for Keys {
    fn desktop(&self) -> &'static str {
        "Windows"
    }

    fn takes_held(&self) -> bool {
        true
    }

    fn keys(&mut self, a: &Action) -> Vec<Code> {
        let chosen = chosen();
        if a.program != WINDOWS {
            return chosen.into_iter().filter(|x| same(&x.0, a)).map(|x| x.1).collect();
        }
        let of = THEIRS.iter().find(|t| t.0 == a.action).map_or(&[][..], |t| t.2);
        of.iter().filter(|c| !chosen.iter().any(|x| x.1 == **c)).copied().collect()
    }

    fn owner(&mut self, c: Code) -> Option<Action> {
        if let Some((a, _)) = chosen().into_iter().find(|x| x.1 == c) {
            return Some(a);
        }
        if let Some(t) = THEIRS.iter().find(|t| t.2.contains(&c)) {
            return Some(theirs(t.0));
        }
        (!only_held(c) && is_taken(c)).then(|| Action { program: "?".into(), action: "?".into(), program_name: "Another program".into(), action_name: String::new() })
    }

    /// What Windows has stays its own underneath: it gets a key back by
    /// nobody else having it.
    fn set(&mut self, a: &Action, keys: &[Code], _run: &str) -> Result<(), String> {
        if matches!(a.program.as_str(), WINDOWS | "?") {
            return Ok(());
        }
        if keys.contains(&(META | 'L' as Code)) {
            return Err("Windows lets nobody else have Win+L".into());
        }
        let mut all = chosen();
        all.retain(|x| !same(&x.0, a) && !keys.contains(&x.1));
        all.extend(keys.iter().map(|c| (a.clone(), *c)));
        let t: String = all.iter().map(|(a, c)| format!("{c}\t{}\t{}\t{}\t{}\n", a.program, a.action, a.program_name, a.action_name)).collect();
        dirs::write(&file(), t.as_bytes()).map_err(|e| format!("It could not be written down: {e}"))?;
        door::send(self.0, "keys");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_its_list() {
        let a = theirs("start");
        let v = parse(&format!("{META_ALONE}\t{}\t{}\t{}\t{}\nbroken\n", a.program, a.action, a.program_name, a.action_name));
        assert_eq!(v, [(a, META_ALONE)]);
        // No key stands for two things.
        let mut all: Vec<Code> = THEIRS.iter().flat_map(|t| t.2).copied().collect();
        all.sort();
        assert!(all.windows(2).all(|w| w[0] != w[1]));
    }
}
