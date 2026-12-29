//! Installed applications: all that Windows lists under "All apps".

use super::dirs::{ROAMING, known};
use super::shell::{APP_ID, COMMENT, Item, TARGET};
use crate::apps::{App, Category};
use crate::dirs;
use crate::kinds::Kind;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, SystemTime};
use sys::windows::registry::{self, Root};
use sys::windows::{Owned, backslashes, com, slashes, wide};

const APPS: &str = "shell:AppsFolder\\";
/// Applications of the Store, each with what it can open.
const PACKAGES: &str = "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\Repository\\Packages";

/// Every application, by name.
pub fn load() -> Vec<App> {
    let Some(folder) = Item::named("shell:AppsFolder") else { return Vec::new() };
    let (skills, games, menu, chosen) = (skills(), games(), menu(), chosen());
    let mut out: Vec<App> = folder
        .children()
        .into_iter()
        .filter_map(|i| {
            let name = i.name();
            let id = i.text(&APP_ID).unwrap_or_else(|| i.id());
            if name.is_empty() || id.is_empty() {
                return None;
            }
            let target = i.text(&TARGET).map(|t| slashes(&t)).unwrap_or_default();
            let place = menu.get(&name.to_lowercase()).cloned().unwrap_or_default();
            let about = About { id: &id, name: &name, target: &target, place: &place, skills: skills.get(&id.to_lowercase()).or_else(|| skills.get(&name.to_lowercase())).copied(), game: games.contains(&target.to_lowercase()) };
            let category = about.category();
            Some(App {
                icon: format!("app:{id}"),
                exec: format!("\"{APPS}{id}\""),
                comment: i.text(&COMMENT).filter(|c| *c != name).unwrap_or_default(),
                keywords: Path::new(&target).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                file: PathBuf::from(&target),
                wm_class: target.rsplit('/').next().unwrap_or("").to_string(),
                category,
                generic: part(&id, &chosen).into(),
                categories: category.name().into(),
                // The app that controls the launcher is found; this very program is not.
                hidden: id == "Zeph.Launcher" || is_paper(&target) || name.to_lowercase().starts_with("uninstall "),
                name,
                id,
                ..App::default()
            })
        })
        .collect();
    out.sort_by_cached_key(|a| a.name.to_lowercase());
    out
}

/// What the user has open the most common things, by the ids of applications.
fn chosen() -> Vec<(String, &'static str)> {
    let common = [("https", "Web Browser"), ("mailto", "Mail"), (".mp3", "Music Player"), (".jpg", "Image Viewer"), (".mp4", "Video Player"), (".txt", "Text Editor")];
    common.into_iter().filter_map(|(what, part)| Some((super::types::default(what).into_iter().next()?, part))).collect()
}

/// What an application is for, in the words that others use too.
fn part(id: &str, chosen: &[(String, &'static str)]) -> &'static str {
    let own = [("Microsoft.Windows.Explorer", "File Manager"), ("immersivecontrolpanel", "System Settings"), ("Microsoft.WindowsTerminal", "Terminal"), ("Microsoft.WindowsCalculator", "Calculator"), ("Microsoft.WindowsStore", "Software")];
    let set = chosen.iter().find(|c| c.0.eq_ignore_ascii_case(id)).map(|c| c.1);
    set.or_else(|| own.iter().find(|o| id.contains(o.0)).map(|o| o.1)).unwrap_or("")
}

/// Manuals and web pages that installers put among the applications.
fn is_paper(target: &str) -> bool {
    let end = target.rsplit('.').next().unwrap_or("").to_lowercase();
    ["html", "htm", "chm", "txt", "pdf", "rtf", "url"].contains(&end.as_str()) || (target.starts_with("http") && target.contains("://"))
}

/// What there is to guess an application's category by.
struct About<'a> {
    id: &'a str,
    name: &'a str,
    target: &'a str,
    /// Its folder in the Start menu.
    place: &'a str,
    skills: Option<Category>,
    game: bool,
}

impl About<'_> {
    fn category(&self) -> Category {
        let (id, target, place) = (self.id.to_lowercase(), self.target.to_lowercase(), self.place.to_lowercase());
        let words = format!("{} {}", self.name.to_lowercase(), place);
        let any = |list: &[&str]| list.iter().any(|w| words.split(|c: char| !c.is_alphanumeric() && c != '+' && c != '#').any(|x| x == *w));
        if self.game || ["steam://", "com.epicgames.launcher://"].iter().any(|s| target.starts_with(s)) || any(&["game", "games", "solitaire", "minecraft", "xbox", "steam"]) {
            Category::Games
        } else if id.contains("immersivecontrolpanel") || id.ends_with(".controlpanel") {
            Category::Settings
        } else if any(&["studio", "code", "developer", "ide", "git", "python", "sdk", "powershell", "debugger", "docker"]) {
            Category::Development
        } else if any(&["browser", "mail", "outlook", "chat", "teams", "discord", "slack", "telegram", "whatsapp", "zoom", "messenger", "onedrive", "dropbox"]) {
            Category::Internet
        } else if any(&["office", "word", "excel", "powerpoint", "onenote", "calendar", "notes", "writer", "calc", "do"]) {
            Category::Office
        } else if any(&["media", "music", "video", "sound", "player", "camera", "spotify", "vlc", "clipchamp"]) {
            Category::Media
        } else if any(&["photos", "photo", "paint", "draw", "gimp", "inkscape", "krita", "blender", "snipping"]) {
            Category::Graphics
        } else if let Some(c) = self.skills {
            c
        } else if ["administrative tools", "windows tools", "system tools", "accessibility", "windows powershell"].contains(&place.as_str())
            || target.contains("/windows/system32/")
            || target.contains("/windows/syswow64/")
            || target.starts_with("::{")
            || target.ends_with(".msc")
        {
            Category::System
        } else {
            Category::Utilities
        }
    }
}

/// The category that suits what an application says it opens.
fn suits(key: &str) -> Option<Category> {
    let links = registry::values(Root::User, &format!("{key}\\URLAssociations"));
    if links.iter().any(|l| ["http", "https", "mailto"].contains(&l.to_lowercase().as_str())) {
        return Some(Category::Internet);
    }
    let mut count = [0; 10];
    for end in registry::values(Root::User, &format!("{key}\\FileAssociations")) {
        let c = match Kind::of(end.trim_start_matches('.').to_lowercase().as_str()) {
            Some(Kind::Videos | Kind::Music) => Category::Media,
            Some(Kind::Pictures) => Category::Graphics,
            Some(Kind::Documents) => Category::Office,
            Some(Kind::Code) => Category::Development,
            _ => Category::Utilities,
        };
        count[c as usize] += 1;
    }
    Category::ALL.into_iter().filter(|c| count[*c as usize] > 0).max_by_key(|c| count[*c as usize])
}

/// What the Store's applications open, by their ids.
fn skills() -> HashMap<String, Category> {
    let mut m = HashMap::new();
    for package in registry::keys(Root::User, PACKAGES) {
        // Name_version_processor_place_publisher
        let (Some(name), Some(publisher)) = (package.split('_').next(), package.rsplit('_').next()) else { continue };
        for app in registry::keys(Root::User, &format!("{PACKAGES}\\{package}")) {
            if let Some(c) = suits(&format!("{PACKAGES}\\{package}\\{app}\\Capabilities")) {
                m.insert(format!("{name}_{publisher}!{app}").to_lowercase(), c);
            }
        }
    }
    // Browsers and mail programs that are not from the Store.
    for (list, c) in [("StartMenuInternet", Category::Internet), ("Mail", Category::Internet), ("Media", Category::Media)] {
        let at = format!("SOFTWARE\\Clients\\{list}");
        for root in [Root::User, Root::Machine] {
            for k in registry::keys(root, &at) {
                let name = registry::string(root, &format!("{at}\\{k}"), "").filter(|n| !n.is_empty()).unwrap_or(k);
                m.insert(name.to_lowercase(), c);
            }
        }
    }
    m
}

/// The programs that Windows takes for games.
fn games() -> Vec<String> {
    const AT: &str = "System\\GameConfigStore\\Children";
    registry::keys(Root::User, AT).iter().filter_map(|k| registry::string(Root::User, &format!("{AT}\\{k}"), "MatchedExeFullPath")).map(|p| slashes(&p).to_lowercase()).collect()
}

/// The folders of the Start menu: everyone's, and the user's own.
fn start_menus() -> Vec<PathBuf> {
    let all = std::env::var("ProgramData").unwrap_or_else(|_| "C:/ProgramData".into());
    [Some(all), known(ROAMING)].into_iter().flatten().map(|d| Path::new(&d).join("Microsoft/Windows/Start Menu/Programs")).collect()
}

/// Which folder of the Start menu a shortcut is in, by its name.
fn menu() -> HashMap<String, String> {
    let mut m = HashMap::new();
    let mut todo: Vec<(PathBuf, String)> = start_menus().into_iter().map(|d| (d, String::new())).collect();
    while let Some((dir, name)) = todo.pop() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                todo.push((e.path(), file));
            } else if let Some((stem, _)) = file.rsplit_once('.') {
                m.insert(stem.to_lowercase(), name.clone());
            }
        }
    }
    m
}

/// When something was last installed or removed.
pub fn stamp() -> Option<SystemTime> {
    let when = |p: &Path| p.metadata().ok()?.modified().ok();
    let mut newest = when(&Path::new(&known(super::dirs::LOCAL)?).join("Packages"));
    for m in start_menus() {
        newest = newest.max(when(&m));
        for e in std::fs::read_dir(m).into_iter().flatten().flatten() {
            if let Ok(d) = e.metadata() {
                newest = newest.max(d.is_dir().then(|| d.modified().ok()).flatten());
            }
        }
    }
    newest
}

pub fn runs(name: &str) -> bool {
    if name.contains(['/', '\\']) { Path::new(name).is_file() } else { find_program(name).is_some() }
}

pub fn find_program(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let ends = if name.contains('.') { vec![""] } else { vec![".exe", ".cmd", ".bat", ".com"] };
    let found = std::env::split_paths(&path).find_map(|d| ends.iter().map(|e| d.join(format!("{name}{e}"))).find(|p| p.is_file()));
    found.map(|p| dirs::text(&p).into())
}

/// What a link leads to.
pub fn leads_to(link: &Path) -> Option<String> {
    Item::named(&link.to_string_lossy())?.text(&TARGET)
}

/// Split a command at its spaces, but not inside double quotes.
pub fn split(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            ' ' | '\t' if !quoted => {
                if std::mem::take(&mut any) || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The program and arguments for a command, with files after them.
pub fn command_line(app: &App, exec: &str, files: &[String]) -> Vec<Vec<String>> {
    let mut line = split(exec);
    if files.is_empty() {
        return vec![line];
    }
    // One from the Start menu is told of files only when started directly.
    if line.first().is_some_and(|l| l.starts_with(APPS)) && app.wm_class.to_lowercase().ends_with(".exe") && app.file.is_file() {
        line = vec![dirs::text(&app.file)];
    }
    line.extend(files.iter().map(|f| if f.contains("://") { f.clone() } else { backslashes(f) }));
    vec![line]
}

/// What opens a window with a command line, and how it is told to run something.
pub fn terminal() -> Vec<String> {
    let shell = if runs("pwsh") { "pwsh.exe" } else { "powershell.exe" };
    vec![shell.into(), "-NoExit".into(), "-Command".into()]
}

#[repr(C)]
struct Execute {
    size: u32,
    mask: u32,
    window: isize,
    verb: *const u16,
    file: *const u16,
    parameters: *const u16,
    directory: *const u16,
    show: i32,
    instance: isize,
    list: *mut c_void,
    class: *const u16,
    key: isize,
    hot_key: u32,
    icon: isize,
    process: isize,
}

#[link(name = "shell32", kind = "raw-dylib")]
unsafe extern "system" {
    fn ShellExecuteExW(what: *mut Execute) -> i32;
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetProcessId(process: isize) -> u32;
}

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn AllowSetForegroundWindow(pid: u32) -> i32;
}

/// Quote an argument so that programs read it back as it was.
fn quoted(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '"']) {
        return a.into();
    }
    let (mut out, mut slashes) = (String::from("\""), 0);
    for c in a.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out + "\""
}

/// Start a program, or open whatever else the shell knows how to. Returns its
/// process id, or nought when it has none of its own.
pub fn start(line: &[String], dir: &str, _token: Option<&str>) -> std::io::Result<u32> {
    let Some((what, args)) = line.split_first() else { return Err(std::io::ErrorKind::InvalidInput.into()) };
    let known = what.contains("://") || what.starts_with("shell:") || what.starts_with("ms-");
    let what = if known { what.clone() } else { backslashes(what) };
    let args = args.iter().map(|a| quoted(a)).collect::<Vec<_>>().join(" ");
    let dir = if dir.is_empty() { dirs::text(&dirs::home()) } else { dir.to_string() };
    run(what, args, backslashes(&dir), "")
}

/// Do what a verb of the shell says with a file: "open", "runas".
pub fn run(what: String, args: String, dir: String, verb: &'static str) -> std::io::Result<u32> {
    let (tell, told) = mpsc::channel();
    let unseen = args.starts_with(UNSEEN);
    // It may ask for permission first, which can take as long as it likes.
    std::thread::spawn(move || {
        com::begin();
        let (file, args, dir, verb16) = (wide(&what), wide(&args), wide(&dir), wide(verb));
        let mut e = Execute {
            size: size_of::<Execute>() as u32,
            // Keep the process, don't use DDE, say nothing when it fails.
            mask: 0x40 | 0x100 | 0x400,
            window: 0,
            verb: if verb.is_empty() { std::ptr::null() } else { verb16.as_ptr() },
            file: file.as_ptr(),
            parameters: args.as_ptr(),
            directory: dir.as_ptr(),
            show: if unseen { 0 } else { 1 },
            instance: 0,
            list: std::ptr::null_mut(),
            class: std::ptr::null(),
            key: 0,
            hot_key: 0,
            icon: 0,
            process: 0,
        };
        // What has a place of its own in the shell goes by that, not by name.
        let list = what.starts_with("shell:::").then(|| Item::found(&what)?.list()).flatten();
        if let Some(l) = list {
            (e.list, e.file, e.mask) = (l, std::ptr::null(), e.mask | 0x4);
        }
        let done = unsafe {
            // Whoever opens it may come to the front, as we are there now.
            AllowSetForegroundWindow(u32::MAX);
            if ShellExecuteExW(&mut e) == 0 { Err(std::io::Error::last_os_error()) } else { Ok(Owned::new(e.process).map_or(0, |p| GetProcessId(p.0))) }
        };
        let _ = tell.send(done);
        list.into_iter().for_each(|l| unsafe { com::free(l) });
    });
    told.recv_timeout(Duration::from_millis(1500)).unwrap_or(Ok(0))
}

/// A line for PowerShell, in a terminal or out of sight.
pub fn shell(line: &str, shown: bool) -> Vec<String> {
    let mut t = terminal();
    if !shown {
        t = vec![t[0].clone(), UNSEEN.into(), "Hidden".into(), "-NoProfile".into(), "-Command".into()];
    }
    t.push(line.into());
    t
}

/// What tells PowerShell not to show itself. It would still for a moment, so
/// `run` sees to it as well.
const UNSEEN: &str = "-WindowStyle";

/// Open a file, a folder or an address with whatever is set for it.
pub fn opener(what: &str) -> Vec<String> {
    vec![what.into()]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands() {
        assert_eq!(split(r#""C:\a b\x.exe"  --new "" c"#), [r"C:\a b\x.exe", "--new", "", "c"]);
        assert_eq!(["a", "a b", r"C:\a b\", r#"say "hi""#, ""].map(quoted), ["a", r#""a b""#, r#""C:\a b\\""#, r#""say \"hi\"""#, r#""""#]);
        let a = App { name: "X".into(), ..Default::default() };
        assert_eq!(command_line(&a, "x --new", &["C:/a b".into()]), [["x", "--new", r"C:\a b"]]);
    }
}
