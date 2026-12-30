//! Putting Zeph where the desktop finds it, and taking it away again.
//! Everything goes in the user's own folders, and `remove` deletes it.

use super::before;
use crate::item::{MODES, Mode};
use crate::rivals;
use crate::update::Package;
use engine::dirs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

pub const ICON: &str = include_str!("../zeph.svg");

/// Where a package of the system puts the program.
const SHARED: &str = "/usr/bin/zeph";
const SHARE: &str = "/usr/share";

struct Places {
    program: PathBuf,
    /// The word people type, when the program itself is elsewhere.
    word: PathBuf,
    entry: PathBuf,
    settings: PathBuf,
    icon: PathBuf,
    login: PathBuf,
}

/// The file this runs from, without what Linux adds once it is replaced.
fn own_file() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let s = me.to_string_lossy();
    Some(s.strip_suffix(" (deleted)").map(PathBuf::from).unwrap_or(me))
}

/// Whether this is the AppImage, and not a program somebody just built.
pub fn appimage() -> bool {
    let mut b = [0; 11];
    std::fs::File::open("/proc/self/exe").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b)).is_ok() && &b[8..] == b"AI\x02"
}

/// The same name for every version, so that keys and menus stay right.
fn image() -> PathBuf {
    let name = format!("Zeph-{}.AppImage", std::env::consts::ARCH);
    // One that waits in the folder for applications already stays where it is.
    let me = own_file().filter(|_| appimage());
    let dirs = ["Applications", "AppImages", "applications", ".local/bin"].map(|d| dirs::home().join(d));
    match me.as_deref().and_then(Path::parent) {
        Some(d) if d != dirs[3] && dirs.iter().any(|x| x == d) => d.join(name),
        _ => dirs[..3].iter().find(|d| d.join(&name).is_file()).or(dirs[..3].iter().find(|d| d.is_dir())).unwrap_or(&dirs[0]).join(name),
    }
}

/// The package this program came in, if it did.
pub fn package() -> Option<Package> {
    static KIND: OnceLock<Package> = OnceLock::new();
    let ours = own_file().is_some_and(|me| me == Path::new(SHARED) && me.is_file()) && Path::new(SHARE).join("applications/zeph.desktop").is_file();
    ours.then(|| {
        *KIND.get_or_init(|| {
            if Path::new("/var/lib/dpkg/info/zeph.list").is_file() {
                Package::Deb
            } else if sys::quietly(Command::new("rpm").args(["-q", "zeph"])) {
                Package::Rpm
            } else {
                Package::Other
            }
        })
    })
}

/// Have the system's own installer do something, once the user gave the password.
fn as_root(args: &[&str]) -> bool {
    sys::quietly(Command::new("pkexec").args(args))
}

fn first_of<'a>(names: &[&'a str]) -> Option<&'a str> {
    names.iter().copied().find(|n| Path::new("/usr/bin").join(n).is_file())
}

fn places() -> Places {
    let login = dirs::config().join("autostart/zeph.desktop");
    if package().is_some() {
        let share = Path::new(SHARE);
        return Places {
            program: SHARED.into(),
            word: SHARED.into(),
            entry: share.join("applications/zeph.desktop"),
            settings: share.join("applications/zeph-settings.desktop"),
            icon: share.join("icons/hicolor/scalable/apps/zeph.svg"),
            login,
        };
    }
    let word = dirs::home().join(".local/bin/zeph");
    let image = image();
    Places {
        program: if appimage() || image.is_file() { image } else { word.clone() },
        word,
        entry: dirs::data_home().join("applications/zeph.desktop"),
        settings: dirs::data_home().join("applications/zeph-settings.desktop"),
        icon: dirs::data_home().join("icons/hicolor/scalable/apps/zeph.svg"),
        login,
    }
}

/// A path as `Exec` wants it.
fn quoted(p: &Path) -> String {
    let s = p.to_string_lossy();
    if s.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+".contains(c)) {
        return s.into_owned();
    }
    let s: String = s.chars().flat_map(|c| ['\\'].into_iter().filter(move |_| "\"`$\\".contains(c)).chain([c])).collect();
    format!("\"{}\"", s.replace('\\', "\\\\").replace('%', "%%"))
}

/// The program that an entry of ours starts: `quoted`, undone.
fn named(entry: &str) -> Option<PathBuf> {
    let x = entry.lines().find_map(|l| l.strip_prefix("Exec="))?.rsplit_once(' ')?.0;
    let Some(x) = x.strip_prefix('"').and_then(|x| x.strip_suffix('"')) else { return Some(x.into()) };
    let x = x.replace("%%", "%").replace("\\\\", "\\");
    let mut chars = x.chars();
    let mut s = String::new();
    while let Some(c) = chars.next() {
        s.push(if c == '\\' { chars.next()? } else { c });
    }
    Some(s.into())
}

fn entry(program: &Path) -> String {
    let x = quoted(program);
    let modes: Vec<_> = MODES.iter().filter(|m| !matches!(m.mode, Mode::Home | Mode::Help)).collect();
    let mut t = format!(
        "[Desktop Entry]\nType=Application\nName=Zeph Launcher\nGenericName=Launcher\nComment=Launch, search and quick tools\nExec={x} toggle\nIcon=zeph\nCategories=Utility;\nKeywords=search;run;find;tools;\nStartupNotify=false\n\
         X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2\nX-KDE-Wayland-Interfaces=org_kde_plasma_window_management\nActions={}\n",
        modes.iter().map(|m| m.id() + ";").collect::<String>()
    );
    for m in modes {
        t += &format!("\n[Desktop Action {0}]\nName={1}\nIcon=zeph\nExec={x} show {0}\n", m.id(), m.name);
    }
    t
}

/// The entry that the AppImage carries for the tools that look inside: the app's.
pub fn entry_inside() -> String {
    settings(Path::new("zeph")).replacen("\nIcon=zeph\n", &format!("\nIcon=zeph\nX-AppImage-Version={}\n", crate::update::VERSION), 1)
}

/// The two entries and the icon as a package has them, below this folder.
pub fn write_entries(root: &Path) -> std::io::Result<()> {
    let share = root.join("usr/share");
    put(&share.join("applications/zeph.desktop"), entry(Path::new(SHARED)).as_bytes(), 0o644)?;
    put(&share.join("applications/zeph-settings.desktop"), settings(Path::new(SHARED)).as_bytes(), 0o644)?;
    put(&share.join("icons/hicolor/scalable/apps/zeph.svg"), ICON.as_bytes(), 0o644)
}

/// Unpack the AppImage into a folder here, as every AppImage can.
pub fn unpack() -> std::io::Result<()> {
    let me = std::fs::read("/proc/self/exe")?;
    let top = Path::new("squashfs-root");
    let mut program = me[..offset().min(me.len())].to_vec();
    program[8..11].fill(0);
    put(&top.join("usr/bin/zeph"), &program, 0o755)?;
    put(&top.join("zeph.desktop"), entry_inside().as_bytes(), 0o644)?;
    put(&top.join("zeph.svg"), ICON.as_bytes(), 0o644)?;
    for (link, to) in [("AppRun", "usr/bin/zeph"), (".DirIcon", "zeph.svg")] {
        let _ = std::fs::remove_file(top.join(link));
        std::os::unix::fs::symlink(to, top.join(link))?;
    }
    println!("squashfs-root");
    Ok(())
}

/// Where the image begins in this file: the program ends with its table of sections.
pub fn offset() -> usize {
    let mut b = [0; 64];
    let _ = std::fs::File::open("/proc/self/exe").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b));
    let num = |at: usize, n: usize| b[at..at + n].iter().rev().fold(0usize, |k, b| k << 8 | *b as usize);
    num(0x28, 8) + num(0x3a, 2) * num(0x3c, 2)
}

fn login(program: &Path) -> String {
    format!("[Desktop Entry]\nType=Application\nName=Zeph\nComment=Waits in the background, ready to open\nExec={} daemon\nIcon=zeph\nNoDisplay=true\nX-KDE-autostart-phase=1\nX-GNOME-Autostart-enabled=true\n", quoted(program))
}

fn settings(program: &Path) -> String {
    let pages = ["Extensions", "Data", "Update"];
    let x = quoted(program);
    let mut t = format!(
        "[Desktop Entry]\nType=Application\nName=Zeph\nGenericName=Launcher settings\nComment=Install, set up, update or remove Zeph Launcher\nExec={x} settings\nIcon=zeph\nCategories=Settings;Utility;\nKeywords=launcher;settings;preferences;theme;extensions;update;\nStartupNotify=true\nStartupWMClass=zeph-settings\nActions={}\n",
        pages.map(|p| p.to_lowercase() + ";").concat()
    );
    for p in pages {
        t += &format!("\n[Desktop Action {0}]\nName={p}\nIcon=zeph\nExec={x} settings {0}\n", p.to_lowercase());
    }
    t
}

/// This program, or the installed one if this one was replaced meanwhile.
pub fn program() -> PathBuf {
    std::env::current_exe().ok().filter(|p| p.is_file()).unwrap_or_else(|| places().program)
}

/// What can install Zeph: this program, also when its file is gone.
pub fn installer() -> PathBuf {
    let p = program();
    if p.is_file() { p } else { format!("/proc/{}/exe", std::process::id()).into() }
}

/// Where the installed program is, or would be.
pub fn home_of_program() -> PathBuf {
    places().program
}

/// Whether this program was started by the name people type, or from the
/// place it is installed in, and not from a file that was fetched.
pub fn at_home() -> bool {
    let Some(me) = own_file() else { return true };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dir = me.parent();
    me == places().program || std::env::split_paths(&path).any(|d| Some(d.as_path()) == dir)
}

/// How the installed program differs from this one: its version, unless both
/// are the same file.
pub fn other_build() -> Option<String> {
    let p = places().program;
    let me = std::env::current_exe().ok().filter(|m| m.is_file() && *m != p)?;
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    if size(&me)? == size(&p)? && std::fs::read(&me).ok()? == std::fs::read(&p).ok()? {
        return None;
    }
    let o = Command::new(&p).arg("version").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
    Some(String::from_utf8_lossy(&o.stdout).trim().rsplit(' ').next().unwrap_or("").to_string())
}

pub fn installed() -> bool {
    let p = places();
    p.program.is_file() && p.entry.is_file()
}

/// Whether Zeph was installed, but its program is gone, and this AppImage can
/// take its place. So it is when someone puts a newer one there by hand, under
/// the name it was fetched with: menus, keys and the login name the old one.
pub fn lost() -> bool {
    let gone = |t: String| named(&t).is_some_and(|p| !p.is_file());
    appimage() && std::fs::read_to_string(places().entry).is_ok_and(gone)
}

pub fn at_login() -> bool {
    places().login.is_file()
}

pub fn set_login(on: bool) -> std::io::Result<()> {
    let p = places();
    if !on {
        return std::fs::remove_file(p.login);
    }
    let program = if p.program.is_file() { p.program } else { program() };
    put(&p.login, login(&program).as_bytes(), 0o644)
}

/// The folder this was built in, when it still is there.
fn source() -> Option<PathBuf> {
    let me = own_file()?;
    let dir = me.parent()?;
    let top = if dir.ends_with("dist") { dir.parent()? } else { dir.parent()?.parent()? };
    ((dir.ends_with("dist") || dir.ends_with("target/release")) && top.join("Cargo.toml").is_file() && top.join("pack").is_file()).then(|| top.to_path_buf())
}

/// Write a file whole or not at all, so a running copy is never torn.
fn put(path: &Path, data: &[u8], mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("/")))?;
    let new = path.with_extension("new");
    std::fs::write(&new, data)?;
    std::fs::set_permissions(&new, std::fs::Permissions::from_mode(mode))?;
    std::fs::rename(&new, path)
}

/// Have a newer version that was fetched take the place of this one. It ends
/// the launcher that waits and starts the new one; an open window stays.
pub fn renew(file: &Path, _window: bool) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(kind) = package() {
        let path = file.to_string_lossy();
        let done = match (kind, first_of(&["dnf", "zypper"])) {
            (Package::Deb, _) => as_root(&["apt-get", "install", "-y", &path]),
            (_, Some("dnf")) => as_root(&["dnf", "install", "-y", &path]),
            (_, Some(_)) => as_root(&["zypper", "--non-interactive", "install", "--allow-unsigned-rpm", &path]),
            _ => as_root(&["rpm", "-U", &path]),
        };
        if !done {
            return Err(format!("The new version was fetched, but not installed. The package is {}", dirs::short(&path)));
        }
        // The new program ends the launcher that waits, and starts in its place.
        sys::quietly(Command::new(SHARED).arg("setup"));
        return Ok(());
    }
    let ready = std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).is_ok();
    if ready && sys::quietly(Command::new(file).arg("setup")) { Ok(()) } else { Err("The new version was fetched, but could not be installed".into()) }
}

/// Install, and give the program that should now wait in the background.
pub fn setup() -> Option<PathBuf> {
    // Asked first, as the files of the old name go.
    let started = before::at_login();
    before::move_in();
    let p = places();
    let done = (|| {
        // Someone who turned the start at login off keeps it off.
        let stays = engine::settings::Settings::load().get("launcher.stay") != Some("no");
        let new = ![&p.program, &p.word, &p.entry].iter().any(|f| f.is_file());
        if package().is_some() {
            // The rest is in its place, and not ours to change.
            return if stays && (p.login.is_file() || started == Some(true)) { put(&p.login, login(&p.program).as_bytes(), 0o644) } else { Ok(()) };
        }
        let login_too = stays && (p.login.is_file() || started.unwrap_or(new));
        let copied = own_file().as_ref() != Some(&p.program) || !p.program.is_file();
        if copied {
            put(&p.program, &std::fs::read("/proc/self/exe")?, 0o755)?;
        }
        if p.word != p.program {
            // In place of the program itself, where one from before is.
            let new = p.word.with_extension("new");
            std::fs::create_dir_all(p.word.parent().unwrap_or(Path::new("/")))?;
            let _ = std::fs::remove_file(&new);
            std::os::unix::fs::symlink(&p.program, &new)?;
            std::fs::rename(&new, &p.word)?;
        }
        put(&p.icon, ICON.as_bytes(), 0o644)?;
        put(&p.entry, entry(&p.program).as_bytes(), 0o644)?;
        put(&p.settings, settings(&p.program).as_bytes(), 0o644)?;
        // The settings window can update it from the folder it was built in.
        // One that was fetched has none, whatever was installed before.
        let from = source().map(|s| s.to_string_lossy().into_owned());
        let kept = engine::settings::source();
        match from {
            Some(f) => std::fs::write(kept, f)?,
            None if copied => _ = std::fs::remove_file(kept),
            None => {}
        }
        if login_too { put(&p.login, login(&p.program).as_bytes(), 0o644) } else { Ok(()) }
    })();
    if let Err(e) = done {
        let e: std::io::Error = e;
        eprintln!("zeph: could not set everything up: {e}");
        return None;
    }
    before::move_out();
    if package().is_some() {
        println!("A package of your system holds Zeph. `zeph settings` gives it a shortcut, and starts it at login.");
        return Some(p.program);
    }
    println!("Installed for you alone:");
    for f in [&p.program, &p.entry, &p.settings, &p.icon, &p.login].into_iter().filter(|f| f.is_file()) {
        println!("  {}", dirs::short(&f.to_string_lossy()));
    }
    if p.word != p.program {
        println!("  {}, so that a terminal knows it by name", dirs::short(&p.word.to_string_lossy()));
    }
    let run = dirs::short(&p.program.to_string_lossy());
    let desk = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    if desk.contains("kde") || desk.contains("gnome") {
        println!("\n`zeph settings` gives it a shortcut, and makes it your launcher.");
    } else {
        println!("\nNow give it a shortcut, in the settings of your desktop:\n  {}", rivals::line(rivals::OPEN));
        println!("The full path of the command is {run}");
    }
    println!("\n`zeph remove` takes all of this away again.");
    Some(p.program)
}

/// What `remove` leaves: history, what was learned, caches, and the settings
/// with their extensions. Those go to the trash, as someone may have written them.
/// In a folder of the user's own they stay.
pub fn erase() {
    let ours = |p: &Path| p.file_name().is_some_and(|n| n == "zeph");
    for d in [dirs::state(), dirs::cache()].into_iter().filter(|d| ours(d)) {
        if let Err(e) = std::fs::remove_dir_all(&d) {
            eprintln!("zeph: could not remove {}: {e}", d.display());
        }
    }
    let kept = engine::settings::usual();
    if ours(&kept) && kept.is_dir() {
        if let Err(e) = engine::files::trash(&kept.to_string_lossy()) {
            eprintln!("zeph: could not move {} to the trash: {e}", kept.display());
        }
    }
}

/// Says whether it is gone. A package stays if the user gave no password.
pub fn remove() -> bool {
    let p = places();
    if let Some(kind) = package() {
        let done = match (kind, first_of(&["dnf", "zypper"])) {
            (Package::Deb, _) => as_root(&["apt-get", "remove", "-y", "zeph"]),
            (Package::Rpm, Some("dnf")) => as_root(&["dnf", "remove", "-y", "zeph"]),
            (Package::Rpm, Some(_)) => as_root(&["zypper", "--non-interactive", "remove", "zeph"]),
            (Package::Rpm, None) => as_root(&["rpm", "-e", "zeph"]),
            (Package::Other, _) => false,
        };
        if !done {
            eprintln!("zeph: the package was not removed. Remove `zeph` the way it was installed");
            return false;
        }
        rivals::undo();
        let _ = std::fs::remove_file(&p.login);
        println!("Removed the package. Your clipboard history and what it learned are still in {}", dirs::short(&dirs::state().to_string_lossy()));
        return true;
    }
    rivals::undo();
    let word = (p.word != p.program).then_some(&p.word);
    for f in [&p.entry, &p.settings, &p.login, &p.icon].into_iter().chain(word).chain([&p.program]) {
        match std::fs::remove_file(f) {
            Ok(()) => println!("Removed {}", dirs::short(&f.to_string_lossy())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => eprintln!("zeph: could not remove {}: {e}", f.display()),
        }
    }
    println!("Your clipboard history and what it learned are still in {}", dirs::short(&dirs::state().to_string_lossy()));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writes_entries() {
        let e = entry(Path::new("/home/a b/50%/zeph"));
        assert!(e.contains("Exec=\"/home/a b/50%%/zeph\" show clipboard\n"), "{e}");
        assert!(entry(Path::new("/usr/bin/zeph")).contains("Exec=/usr/bin/zeph toggle\n"));
        let s = settings(Path::new("/usr/bin/zeph"));
        assert!(s.contains("Exec=/usr/bin/zeph settings\n") && s.contains("Exec=/usr/bin/zeph settings extensions\n"), "{s}");
        assert!(e.contains("Actions=apps;files;clipboard;"), "{e}");
    }

    #[test]
    fn finds_the_program_of_an_entry() {
        for p in ["/usr/bin/zeph", "/home/a b/50%/zeph", "/home/a\"b`c$d\\e/%%/zeph"] {
            assert_eq!(named(&entry(Path::new(p))), Some(p.into()));
        }
        assert_eq!(named("[Desktop Entry]\nName=Zeph\n"), None);
    }
}
