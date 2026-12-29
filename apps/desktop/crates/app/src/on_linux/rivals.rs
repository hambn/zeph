//! The launchers of Linux: those that belong to the desktop, and those that
//! are programs, which can be stopped and may start again.

use crate::desk::{self, pretending};
use crate::rivals::{Desk, OPEN, Rival};
use engine::dirs;
use host::keys::{ALT, Action, META_ALONE};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What the switch for the default launcher takes over.
pub const DEFAULT: &str = "Opens with the Meta key, and with the keys of KRunner.";
/// Where the menu of the desktop is.
pub const PANEL: &str = "The menu in your panel";

/// The menu in the panel of Plasma, which has the Meta key from the start.
pub fn menu() -> Action {
    Action { program: "plasmashell".into(), action: "activate application launcher".into(), program_name: "plasmashell".into(), action_name: "Activate Application Launcher".into() }
}

/// Its search, KRunner.
pub fn runner() -> Action {
    Action { program: "org.kde.krunner.desktop".into(), action: "_launch".into(), program_name: "KRunner".into(), action_name: "KRunner".into() }
}

/// The launchers in the panels of Plasma, by name.
fn panel_menus() -> Vec<String> {
    let t = std::fs::read_to_string(dirs::config().join("plasma-org.kde.plasma.desktop-appletsrc")).unwrap_or_default();
    let mut v: Vec<String> = Vec::new();
    for id in t.lines().filter_map(|l| l.strip_prefix("plugin=")) {
        let name = match id {
            "org.kde.plasma.kickoff" => Some("Application Launcher".to_string()),
            "org.kde.plasma.kicker" => Some("Application Menu".into()),
            "org.kde.plasma.kickerdash" => Some("Application Dashboard".into()),
            _ => std::iter::once(dirs::data_home()).chain(dirs::data()).find_map(|d| {
                let t = std::fs::read_to_string(d.join("plasma/plasmoids").join(id).join("metadata.json")).ok()?;
                if !t.contains("org.kde.plasma.launchermenu") {
                    return None;
                }
                let name = t.split("\"Name\"").nth(1)?.split('"').nth(1)?;
                Some(name.to_string())
            }),
        };
        v.extend(name.filter(|n| !v.contains(n)));
    }
    v
}

/// The launchers that belong to the desktop: name, whose keys, and whether it
/// is part of the panel.
pub fn built_in(desk: Desk) -> Vec<(String, Action, bool)> {
    if desk != Desk::Kde {
        return Vec::new();
    }
    let names = panel_menus();
    let panel = (!names.is_empty()).then(|| (names.join(" and "), menu(), true));
    panel.into_iter().chain([("KRunner".into(), runner(), false)]).collect()
}

/// Some of each kind, for pictures.
pub fn sample() -> Vec<Rival> {
    let r = |name: &str| Rival { name: name.into(), ..Rival::default() };
    vec![
        Rival { action: Some(menu()), keys: vec![META_ALONE, ALT | 0x0100_0030], panel: true, ..r("Application Launcher") },
        Rival { action: Some(runner()), keys: vec![ALT | 0x20, ALT | 0x0100_0031], bytes: Some(61 << 20), ..r("KRunner") },
        Rival { bytes: Some(84 << 20), login: true, ..r("Ulauncher") },
        Rival { stopped: true, ..r("Rofi") },
    ]
}

/// What to write in the desktop's own file, where there is no service.
pub fn line(id: &str) -> String {
    let desk = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    let run = if id == OPEN { "zeph".to_string() } else { format!("zeph show {id}") };
    if desk.contains("hyprland") {
        format!("bind = SUPER, Space, exec, {run}")
    } else if desk.contains("niri") {
        format!("Mod+Space {{ spawn-sh \"{run}\"; }}")
    } else if desk.contains("sway") {
        format!("bindsym Mod4+space exec {run}")
    } else {
        run
    }
}

/// Launchers that are programs of their own: what they are called, and what
/// their processes are.
pub const PROGRAMS: &[(&str, &[&str])] = &[
    ("KRunner", &["krunner"]),
    ("Rofi", &["rofi"]),
    ("Wofi", &["wofi"]),
    ("Fuzzel", &["fuzzel"]),
    ("Walker", &["walker"]),
    ("Elephant, which works for Walker", &["elephant"]),
    ("Vicinae", &["vicinae", "vicinae-server"]),
    ("Ulauncher", &["ulauncher"]),
    ("Albert", &["albert"]),
    ("Cobalt Launcher", &["cobalt-launcher"]),
    ("Tofi", &["tofi", "tofi-drun"]),
    ("bemenu", &["bemenu", "bemenu-run"]),
    ("Anyrun", &["anyrun"]),
    ("nwg-drawer", &["nwg-drawer"]),
    ("Synapse", &["synapse"]),
    ("Kupfer", &["kupfer"]),
    ("Sherlock", &["sherlock"]),
    ("Onagre", &["onagre"]),
    ("Application Finder", &["xfce4-appfinder"]),
    ("LXQt Runner", &["lxqt-runner"]),
    ("Cerebro", &["cerebro"]),
    ("Ueli", &["ueli"]),
    ("Gauntlet", &["gauntlet"]),
    ("Pop Launcher", &["pop-launcher"]),
    ("Flare", &["flare-launcher"]),
    ("GNOME Do", &["gnome-do"]),
];

struct Entry {
    path: PathBuf,
    program: String,
    hidden: bool,
    /// Hidden by this program.
    ours: bool,
}

const MARK: &str = "X-Zeph-Stopped=true";
const COPY: &str = "X-Zeph-Copy=true";

/// What a line in `Exec` starts, without its folder.
fn started(exec: &str) -> String {
    let words = exec.split_whitespace().map(|w| w.trim_matches('"'));
    let mut words = words.skip_while(|w| matches!(*w, "env" | "sh" | "bash" | "-c" | "nohup" | "setsid" | "uwsm" | "app" | "--") || (w.contains('=') && !w.starts_with('/')));
    words.next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string()
}

fn autostarts() -> Vec<Entry> {
    let own = dirs::config().join("autostart");
    let system = std::env::var("XDG_CONFIG_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/etc/xdg".into());
    let mut seen: Vec<std::ffi::OsString> = Vec::new();
    let mut v = Vec::new();
    for d in std::iter::once(own).chain(system.split(':').map(|d| Path::new(d).join("autostart"))) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            // The user's own file stands for the system's one of that name.
            if seen.contains(&e.file_name()) || e.path().extension().is_none_or(|x| x != "desktop") {
                continue;
            }
            seen.push(e.file_name());
            let t = std::fs::read_to_string(e.path()).unwrap_or_default();
            let has = |l: &str| t.lines().any(|x| x.trim() == l);
            v.push(Entry { path: e.path(), program: t.lines().find_map(|l| l.strip_prefix("Exec=")).map(started).unwrap_or_default(), hidden: has("Hidden=true"), ours: has(MARK) });
        }
    }
    v
}

/// The entry with a mark that keeps it from starting, and without it.
fn hide(t: &str, copy: bool) -> String {
    let mut out = String::new();
    for l in t.lines().filter(|l| !l.starts_with("Hidden=")) {
        out += l;
        out.push('\n');
        if l.trim() == "[Desktop Entry]" {
            out += &format!("Hidden=true\n{MARK}\n{}", if copy { format!("{COPY}\n") } else { String::new() });
        }
    }
    out
}

fn unhide(t: &str) -> String {
    t.lines().filter(|l| !matches!(l.trim(), "Hidden=true" | MARK)).map(|l| format!("{l}\n")).collect()
}

fn units_file() -> PathBuf {
    dirs::state().join("units-stopped")
}

fn units() -> Vec<String> {
    std::fs::read_to_string(units_file()).unwrap_or_default().lines().map(String::from).collect()
}

fn keep_units(v: &[String]) {
    if v.is_empty() {
        let _ = std::fs::remove_file(units_file());
    } else {
        let _ = dirs::write(&units_file(), (v.join("\n") + "\n").as_bytes());
    }
}

fn belongs(unit: &str, all: &[&str]) -> bool {
    all.iter().any(|n| unit.contains(n))
}

fn systemctl(args: &[&str]) -> Option<String> {
    let o = Command::new("systemctl").arg("--user").args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// What starts at login, read once for all of them.
pub struct Starts(Vec<Entry>, Vec<String>);
impl Starts {
    pub fn read() -> Starts {
        Starts(autostarts(), units())
    }

    /// Whether this program starts at login, and whether Zeph keeps it from that.
    pub fn of(&self, all: &[&str]) -> (bool, bool) {
        let of = |hidden: bool| self.0.iter().any(|e| all.contains(&e.program.as_str()) && e.ours == hidden && e.hidden == hidden);
        (of(false), of(true) || self.1.iter().any(|u| belongs(u, all)))
    }
}

/// End it, and keep it from starting at the next login.
pub fn stop(name: &str) -> Result<(), String> {
    if pretending() {
        return Ok(());
    }
    let all = PROGRAMS.iter().find(|p| p.0 == name).map(|p| p.1).ok_or("It is not a program of its own")?;
    for e in autostarts().into_iter().filter(|e| !e.hidden && all.contains(&e.program.as_str())) {
        let own = dirs::config().join("autostart");
        let t = std::fs::read_to_string(&e.path).map_err(|e| e.to_string())?;
        let copy = !e.path.starts_with(&own);
        let to = own.join(e.path.file_name().unwrap_or_default());
        let _ = std::fs::create_dir_all(&own);
        std::fs::write(&to, hide(&t, copy)).map_err(|e| format!("Its start at login could not be changed: {e}"))?;
    }
    let running = || desk::system().processes().into_iter().filter(|r| all.contains(&r.0.as_str())).flat_map(|r| r.1).collect::<Vec<i32>>();
    for pid in running() {
        // A service is ended by the one that would start it again.
        let group = std::fs::read_to_string(format!("/proc/{pid}/cgroup")).unwrap_or_default();
        let unit = group.trim().rsplit('/').next().filter(|u| u.ends_with(".service") && belongs(u, all)).map(String::from);
        if let Some(u) = unit {
            if systemctl(&["is-enabled", &u]).as_deref() == Some("enabled") {
                systemctl(&["disable", &u]);
                let mut v = units();
                if !v.contains(&u) {
                    v.push(u.clone());
                    keep_units(&v);
                }
            }
            systemctl(&["stop", &u]);
        }
        sys::end_process(pid, false);
    }
    for _ in 0..30 {
        if running().is_empty() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(format!("{name} was asked to end, but still runs"))
}

/// Let it start at login again.
pub fn allow(name: &str) -> Result<(), String> {
    if pretending() {
        return Ok(());
    }
    let all = PROGRAMS.iter().find(|p| p.0 == name).map(|p| p.1).unwrap_or(&[]);
    for e in autostarts().into_iter().filter(|e| e.ours && all.contains(&e.program.as_str())) {
        let t = std::fs::read_to_string(&e.path).map_err(|e| e.to_string())?;
        let r = if t.lines().any(|l| l.trim() == COPY) { std::fs::remove_file(&e.path) } else { std::fs::write(&e.path, unhide(&t)) };
        r.map_err(|e| format!("Its start at login could not be changed: {e}"))?;
    }
    let (mine, rest): (Vec<String>, Vec<String>) = units().into_iter().partition(|u| belongs(u, all));
    for u in &mine {
        systemctl(&["enable", u]);
    }
    keep_units(&rest);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_and_shows() {
        let t = "[Desktop Entry]\nName=Ulauncher\nExec=env A=1 /usr/bin/ulauncher --hide-window\n\n[Desktop Action x]\nName=X\n";
        let h = hide(t, false);
        assert!(h.starts_with("[Desktop Entry]\nHidden=true\n"), "{h}");
        assert_eq!(unhide(&h), t);
        assert!(hide(t, true).contains(COPY));
        assert_eq!(started("env A=1 /usr/bin/ulauncher --hide-window"), "ulauncher");
        assert_eq!(started("\"/opt/My/albert\" x"), "albert");
    }
}
