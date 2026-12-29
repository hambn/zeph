//! Installed applications, from their desktop files.

use crate::apps::{Action, App, Category};
use crate::dirs;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

fn category(list: &str) -> Category {
    let has = |c: &str| list.split(';').any(|x| x == c);
    // Order matters: many apps claim several, and the first is what people expect.
    for (names, c) in [
        (&["Game"][..], Category::Games),
        (&["Settings", "DesktopSettings", "PackageManager"], Category::Settings),
        (&["Development", "IDE"], Category::Development),
        (&["Graphics", "Photography"], Category::Graphics),
        (&["AudioVideo", "Audio", "Video", "Player"], Category::Media),
        (&["Network", "WebBrowser", "Chat", "Email"], Category::Internet),
        (&["Office", "WordProcessor"], Category::Office),
        (&["Education", "Science"], Category::Education),
        (&["System", "TerminalEmulator"], Category::System),
    ] {
        if names.iter().any(|n| has(n)) {
            return c;
        }
    }
    Category::Utilities
}

/// `key=value` lines of one group.
fn groups(text: &str) -> Vec<(&str, HashMap<&str, &str>)> {
    let mut out: Vec<(&str, HashMap<&str, &str>)> = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        if let Some(g) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            out.push((g, HashMap::new()));
        } else if let (Some((k, v)), Some(g)) = (l.split_once('='), out.last_mut()) {
            if !k.starts_with('#') && !k.contains('[') {
                g.1.insert(k.trim_end(), v.trim_start());
            }
        }
    }
    out
}

fn plain(s: &str) -> String {
    s.replace("\\s", " ").replace("\\n", "\n").replace("\\t", "\t").replace("\\\\", "\\")
}

fn read(path: &Path, id: String, desktops: &[String]) -> Option<App> {
    let text = std::fs::read_to_string(path).ok()?;
    let g = groups(&text);
    let e = &g.iter().find(|g| g.0 == "Desktop Entry")?.1;
    let get = |k: &str| e.get(k).copied().unwrap_or("");
    if get("Type") != "Application" || get("Hidden") == "true" || get("Name").is_empty() {
        return None;
    }
    // Without a desktop to name, nothing is listed: an empty name is no name.
    let listed = |k: &str| get(k).split(';').filter(|d| !d.is_empty()).any(|d| desktops.iter().any(|x| x.eq_ignore_ascii_case(d)));
    let mut hidden = get("NoDisplay") == "true" || (!get("OnlyShowIn").is_empty() && !listed("OnlyShowIn")) || listed("NotShowIn");
    if !get("TryExec").is_empty() && !runs(get("TryExec")) {
        hidden = true;
    }
    let mut exec = plain(get("Exec"));
    if exec.is_empty() {
        exec = format!("gapplication launch {id}");
    }
    // The launcher itself: whoever looks at this list has it open already.
    // The app that controls it has an entry of its own.
    if id == "zeph" {
        hidden = true;
    }
    let actions = get("Actions")
        .split(';')
        .filter(|a| !a.is_empty())
        .filter_map(|a| {
            let s = g.iter().find(|g| g.0.strip_prefix("Desktop Action ") == Some(a))?;
            Some(Action { name: plain(s.1.get("Name")?), exec: plain(s.1.get("Exec")?) })
        })
        .collect();
    Some(App {
        name: plain(get("Name")),
        generic: plain(get("GenericName")),
        comment: plain(get("Comment")),
        keywords: get("Keywords").replace(';', " "),
        icon: get("Icon").to_string(),
        exec,
        dir: get("Path").to_string(),
        file: path.to_path_buf(),
        terminal: get("Terminal") == "true",
        category: category(get("Categories")),
        categories: get("Categories").to_string(),
        mimes: get("MimeType").split(';').filter(|m| !m.is_empty()).map(String::from).collect(),
        actions,
        hidden,
        wm_class: get("StartupWMClass").to_string(),
        id,
    })
}

pub fn runs(name: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let ok = |p: &Path| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if name.contains('/') { ok(Path::new(name)) } else { find_program(name).is_some_and(|p| ok(&p)) }
}

pub fn find_program(name: &str) -> Option<PathBuf> {
    std::env::var("PATH").unwrap_or_default().split(':').map(|d| Path::new(d).join(name)).find(|p| p.is_file())
}

/// Every application, by name. `stamp` tells when any of the folders changed.
pub fn load() -> Vec<App> {
    let desktops: Vec<String> = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').map(String::from).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for d in dirs::data() {
        let base = d.join("applications");
        let mut todo = vec![(base.clone(), String::new())];
        while let Some((dir, prefix)) = todo.pop() {
            let Ok(list) = std::fs::read_dir(&dir) else { continue };
            for e in list.flatten() {
                let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
                if p.is_dir() {
                    if prefix.len() < 100 {
                        todo.push((p, format!("{prefix}{name}-")));
                    }
                } else if let Some(n) = name.strip_suffix(".desktop") {
                    let id = format!("{prefix}{n}");
                    // The first one found hides those of the same name later on.
                    if seen.insert(id.clone()) {
                        out.extend(read(&p, id, &desktops));
                    }
                }
            }
        }
    }
    out.sort_by_cached_key(|a| a.name.to_lowercase());
    out
}

pub fn stamp() -> Option<SystemTime> {
    dirs::data().iter().filter_map(|d| d.join("applications").metadata().ok()?.modified().ok()).max()
}

/// Split a command the way the desktop entry rules say.
pub fn split(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut any) = (Vec::new(), String::new(), None, false);
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match (c, quoted) {
            ('"' | '\'', None) => {
                quoted = Some(c);
                any = true;
            }
            (c, Some(q)) if c == q => quoted = None,
            ('\\', q) if q != Some('\'') => cur.extend(it.next()),
            (' ' | '\t', None) => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (c, _) => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The program and arguments for an `Exec` line, with files filled in.
pub fn command_line(app: &App, exec: &str, files: &[String]) -> Vec<Vec<String>> {
    let parts = split(exec);
    let url = |f: &String| if f.contains("://") { f.clone() } else { format!("file://{}", crate::web::encode_path(f)) };
    let build = |files: &[String]| {
        let mut out = Vec::new();
        for p in &parts {
            match p.as_str() {
                "%f" | "%F" => out.extend(files.iter().cloned()),
                "%u" | "%U" => out.extend(files.iter().map(|f| if parts.len() > 0 && !f.contains("://") { f.clone() } else { url(f) })),
                "%i" if !app.icon.is_empty() => out.extend(["--icon".into(), app.icon.clone()]),
                "%i" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => {}
                "%c" => out.push(app.name.clone()),
                "%k" => out.push(app.file.to_string_lossy().into_owned()),
                _ => {
                    let first = files.first().cloned().unwrap_or_default();
                    out.push(p.replace("%%", "\u{1}").replace("%u", &first).replace("%U", &first).replace("%f", &first).replace("%F", &first).replace("%c", &app.name).replace('\u{1}', "%"));
                }
            }
        }
        out
    };
    let single = files.len() > 1 && parts.iter().any(|p| p.contains("%f") || p.contains("%u"));
    let mut all = if single { files.iter().map(|f| build(std::slice::from_ref(f))).collect() } else { vec![build(files)] };
    if app.terminal {
        for c in &mut all {
            let mut t = terminal();
            t.append(c);
            *c = t;
        }
    }
    all
}

/// The user's terminal, and how it is told to run something.
pub fn terminal() -> Vec<String> {
    let kde = std::fs::read_to_string(dirs::config().join("kdeglobals")).unwrap_or_default();
    let set = kde.lines().find_map(|l| l.strip_prefix("TerminalApplication=")).map(|s| s.split_whitespace().next().unwrap_or("").to_string());
    let names = set.into_iter().chain(std::env::var("TERMINAL").ok()).chain(["konsole", "ghostty", "kitty", "alacritty", "foot", "wezterm", "ptyxis", "kgx", "gnome-terminal", "xterm"].map(String::from));
    for n in names {
        if !n.is_empty() && runs(&n) {
            let base = n.rsplit('/').next().unwrap_or(&n).to_string();
            return match base.as_str() {
                "gnome-terminal" | "kgx" | "ptyxis" => vec![n, "--".into()],
                "kitty" | "foot" => vec![n],
                "wezterm" => vec![n, "start".into(), "--".into()],
                _ => vec![n, "-e".into()],
            };
        }
    }
    vec!["xterm".into(), "-e".into()]
}

/// A line for the user's shell, in a terminal or out of sight.
pub fn shell(line: &str, shown: bool) -> Vec<String> {
    if shown {
        let mut t = terminal();
        t.extend(["sh", "-c", "s=${SHELL:-sh}; \"$s\" -c \"$1\"; exec \"$s\"", "sh", line].map(String::from));
        return t;
    }
    vec![std::env::var("SHELL").unwrap_or_else(|_| "sh".into()), "-c".into(), line.into()]
}

/// Open a file, a folder or an address with whatever is set for it.
pub fn opener(what: &str) -> Vec<String> {
    vec!["xdg-open".into(), what.into()]
}

/// Start a program so that it lives on without us. Returns its process id.
pub fn start(line: &[String], dir: &str, token: Option<&str>) -> std::io::Result<u32> {
    let Some((prog, args)) = line.split_first() else { return Err(std::io::ErrorKind::InvalidInput.into()) };
    let mut c = Command::new(prog);
    c.args(args);
    c.current_dir(if !dir.is_empty() && Path::new(dir).is_dir() { PathBuf::from(dir) } else { dirs::home() });
    if let Some(t) = token {
        c.env("XDG_ACTIVATION_TOKEN", t).env("DESKTOP_STARTUP_ID", t);
    }
    c.env_remove("WAYLAND_SOCKET");
    sys::spawn_detached(&mut c)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands() {
        assert_eq!(split(r#"sh -c "echo \"hi there\"" 'a b' ''"#), ["sh", "-c", "echo \"hi there\"", "a b", ""]);
        let a = App { name: "X".into(), ..Default::default() };
        assert_eq!(command_line(&a, "x --new %U", &[]), [["x", "--new"]]);
        assert_eq!(command_line(&a, "x %f", &["/a".into(), "/b".into()]).len(), 2);
        assert_eq!(command_line(&a, "x %F", &["/a".into(), "/b".into()]), [["x", "/a", "/b"]]);
    }
}
