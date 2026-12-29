//! The launchers of Windows: its own Start menu and search, and those that
//! are programs, which can be stopped and may start again.

use crate::desk::{self, pretending};
use crate::rivals::{Desk, Rival};
use engine::dirs;
use host::keys::{Action, CTRL, Code, META, META_ALONE};
use std::path::PathBuf;
use std::time::Duration;
use sys::windows::registry::{self, Root};
use sys::windows::slashes;
use platform::windows::shortcuts::theirs;

/// What the switch for the default launcher takes over.
pub const DEFAULT: &str = "Opens with the Windows key, and with the keys of Windows Search.";
/// Where the menu of the desktop is.
pub const PANEL: &str = "The menu in your taskbar";

/// The Start menu, which has the Windows key from the start.
pub fn menu() -> Action {
    theirs("start")
}

pub fn runner() -> Action {
    theirs("search")
}

/// The launchers that belong to the desktop: name, whose keys, and whether it
/// is part of the panel.
pub fn built_in(_: Desk) -> Vec<(String, Action, bool)> {
    vec![("Start menu".into(), menu(), true), ("Windows Search".into(), runner(), false)]
}

/// Some of each kind, for pictures.
pub fn sample() -> Vec<Rival> {
    let r = |name: &str| Rival { name: name.into(), ..Rival::default() };
    vec![
        Rival { action: Some(menu()), keys: vec![META_ALONE, CTRL | 0x0100_0000], panel: true, ..r("Start menu") },
        Rival { action: Some(runner()), keys: vec![META | 'S' as Code, META | 'Q' as Code], ..r("Windows Search") },
        Rival { bytes: Some(84 << 20), login: true, ..r("Flow Launcher") },
        Rival { stopped: true, ..r("Wox") },
    ]
}

/// What starts Zeph, for those who give it keys in another way.
pub fn line(_: &str) -> String {
    "zeph".into()
}

/// Launchers that are programs of their own: what they are called, and what
/// their processes are, or their packages from the Store.
pub const PROGRAMS: &[(&str, &[&str])] = &[
    (POWERTOYS, &["PowerToys.PowerLauncher"]),
    ("Command Palette", &["Microsoft.CmdPal.UI", "Microsoft.CommandPalette"]),
    ("Flow Launcher", &["Flow.Launcher"]),
    ("Wox", &["Wox", "wox-windows-amd64"]),
    ("Raycast", &["Raycast", "Raycast.Raycast"]),
    ("Listary", &["Listary"]),
    ("Fluent Search", &["FluentSearch", "21814BlastApps.BlastSearch"]),
    ("Keypirinha", &["keypirinha", "keypirinha-x64", "keypirinha-x86"]),
    ("Ueli", &["ueli"]),
    ("Launchy", &["Launchy"]),
    ("Executor", &["Executor"]),
    ("Find and Run Robot", &["FindAndRunRobot"]),
    ("Cerebro", &["Cerebro"]),
    ("Albert", &["albert"]),
    ("Vicinae", &["vicinae"]),
];

/// It belongs to PowerToys, which starts it by itself.
const POWERTOYS: &str = "PowerToys Run";

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
/// Applications of the Store, each with what it wants to start.
const STORE: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";
const STARTUP: u128 = 0xB97D20BB_F46A_4C97_BA10_5E3608430854;

/// Where Windows notes whether the user lets something start.
#[derive(Clone, PartialEq, Debug)]
struct Switch {
    path: String,
    name: String,
}

struct Entry {
    program: String,
    on: bool,
    switch: Switch,
}

impl Switch {
    /// A package has a number, all others have bytes.
    fn is_package(&self) -> bool {
        self.path.starts_with(STORE)
    }

    fn on(&self) -> bool {
        if self.is_package() {
            return registry::number(Root::User, &self.path, &self.name).is_some_and(|n| n == 2 || n == 4);
        }
        registry::bytes(Root::User, &self.path, &self.name).and_then(|b| b.first().copied()).is_none_or(|b| b & 1 == 0)
    }

    fn set(&self, on: bool) -> Result<(), String> {
        let done = if self.is_package() {
            registry::set_number(Root::User, &self.path, &self.name, if on { 2 } else { 1 })
        } else {
            let mut b = [0; 12];
            b[0] = if on { 2 } else { 3 };
            registry::set_bytes(Root::User, &self.path, &self.name, &b)
        };
        if done { Ok(()) } else { Err("Its start at login could not be changed".into()) }
    }
}

/// The program in a command, without its folder and its ending.
fn started(line: &str) -> String {
    let l = line.trim();
    let whole = match l.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(""),
        None => l.to_lowercase().find(".exe").and_then(|at| l.get(..at + 4)).unwrap_or(l),
    };
    let name = slashes(whole).rsplit('/').next().unwrap_or("").to_string();
    name.to_lowercase().strip_suffix(".exe").and_then(|n| name.get(..n.len())).unwrap_or(&name).to_string()
}

/// All that Windows starts for this user at login, and the user can turn off.
fn entries() -> Vec<Entry> {
    let mut v: Vec<Entry> = Vec::new();
    let mut add = |program: String, path: String, name: String| {
        let switch = Switch { path, name };
        v.push(Entry { program, on: switch.on(), switch });
    };
    for name in registry::values(Root::User, RUN) {
        let line = registry::string(Root::User, RUN, &name).unwrap_or_default();
        add(started(&line), format!("{APPROVED}\\Run"), name);
    }
    for f in dirs::known(STARTUP).and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() {
        let target = engine::apps::leads_to(&f.path()).unwrap_or_else(|| dirs::text(&f.path()));
        add(started(&target), format!("{APPROVED}\\StartupFolder"), f.file_name().to_string_lossy().into_owned());
    }
    for package in registry::keys(Root::User, STORE) {
        let name = package.split('_').next().unwrap_or("").to_string();
        if !PROGRAMS.iter().any(|p| belongs(&name, p.1)) {
            continue;
        }
        for task in registry::keys(Root::User, &format!("{STORE}\\{package}")) {
            let path = format!("{STORE}\\{package}\\{task}");
            if registry::number(Root::User, &path, "State").is_some() {
                add(name.clone(), path, "State".into());
            }
        }
    }
    v
}

fn belongs(program: &str, all: &[&str]) -> bool {
    all.iter().any(|n| n.eq_ignore_ascii_case(program))
}

/// Which of them were turned off here, and so may be turned on again.
fn record() -> PathBuf {
    dirs::state().join("starts-stopped")
}

fn stopped() -> Vec<Switch> {
    let one = |l: &str| l.split_once('\t').map(|(path, name)| Switch { path: path.into(), name: name.into() });
    std::fs::read_to_string(record()).unwrap_or_default().lines().filter_map(one).collect()
}

fn write_down(v: &[Switch]) -> Result<(), String> {
    if v.is_empty() {
        let _ = std::fs::remove_file(record());
        return Ok(());
    }
    let t: String = v.iter().map(|s| format!("{}\t{}\n", s.path, s.name)).collect();
    dirs::write(&record(), t.as_bytes()).map_err(|e| format!("It could not be written down: {e}"))
}

/// What starts at login, read once for all of them.
pub struct Starts(Vec<Entry>, Vec<Switch>);

impl Starts {
    pub fn read() -> Starts {
        Starts(entries(), stopped())
    }

    /// Whether this program starts at login, and whether Zeph keeps it from that.
    pub fn of(&self, all: &[&str]) -> (bool, bool) {
        let mine = || self.0.iter().filter(|e| belongs(&e.program, all));
        (mine().any(|e| e.on), mine().any(|e| !e.on && self.1.contains(&e.switch)))
    }
}

fn processes(name: &str) -> Result<&'static [&'static str], String> {
    PROGRAMS.iter().find(|p| p.0 == name).map(|p| p.1).ok_or_else(|| "It is not a program of its own".into())
}

/// End it, and keep it from starting at the next login.
pub fn stop(name: &str) -> Result<(), String> {
    if pretending() {
        return Ok(());
    }
    let all = processes(name)?;
    let mut noted = stopped();
    for e in entries().into_iter().filter(|e| e.on && belongs(&e.program, all)) {
        if !noted.contains(&e.switch) {
            noted.push(e.switch.clone());
            write_down(&noted)?;
        }
        e.switch.set(false)?;
    }
    let running = || desk::system().processes().into_iter().filter(|r| belongs(&r.0, all)).flat_map(|r| r.1).collect::<Vec<i32>>();
    // Most of them only hide when their window is closed.
    for force in [false, true] {
        running().into_iter().for_each(|pid| _ = sys::end_process(pid, force));
        for _ in 0..10 {
            if running().is_empty() {
                return if name == POWERTOYS { Err("Ended. PowerToys starts it again, unless you turn it off there".into()) } else { Ok(()) };
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Err(format!("{name} was asked to end, but still runs"))
}

/// Let it start at login again.
pub fn allow(name: &str) -> Result<(), String> {
    if pretending() {
        return Ok(());
    }
    let all = processes(name)?;
    let mut noted = stopped();
    if noted.is_empty() {
        return Ok(());
    }
    for e in entries().into_iter().filter(|e| belongs(&e.program, all) && noted.contains(&e.switch)).collect::<Vec<_>>() {
        if !e.on {
            e.switch.set(true)?;
        }
        noted.retain(|s| *s != e.switch);
    }
    write_down(&noted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_starts() {
        assert_eq!(started(r#""C:\Users\a b\AppData\Local\FlowLauncher\Flow.Launcher.exe" --hidden"#), "Flow.Launcher");
        assert_eq!(started(r"C:\Program Files\Wox\Wox.EXE /x"), "Wox");
        assert_eq!(started("C:/a/keypirinha-x64.exe"), "keypirinha-x64");
        assert!(belongs("wox", &["Wox"]) && !belongs("woxy", &["Wox"]));
        assert!(dirs::known(STARTUP).unwrap().contains(":/"));
    }

    #[test]
    fn turns_a_start_off_and_on() {
        // A place of its own, not the one that Windows looks at.
        let path = format!("Software\\ZephTest{}", std::process::id());
        let s = Switch { path: path.clone(), name: "x".into() };
        assert!(s.on());
        s.set(false).unwrap();
        assert!(!s.on());
        s.set(true).unwrap();
        assert!(s.on());
        registry::remove(Root::User, &path);
    }
}
