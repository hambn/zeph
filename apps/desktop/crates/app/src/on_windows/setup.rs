//! Putting Zeph where Windows finds it, and taking it away again. Everything
//! is the user's own: a folder with the program, two entries in the Start
//! menu, and a few values in their part of the registry. `remove` deletes it.

use crate::rivals;
use engine::dirs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use sys::windows::registry::{self, Root::User};
use sys::windows::{backslashes, slashes};
use platform::windows::links::{self, Link};

pub const ICON: &str = include_str!("../zeph.svg");
/// What the taskbar and the Start menu know the two applications by.
pub const APP: &str = "Zeph";
pub const LAUNCHER: &str = "Zeph.Launcher";

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// What the user turned off in the Task Manager or the settings of Windows.
pub const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// Windows notes here that it told the user of a new start at login.
const TOLD: &str = r"Software\Microsoft\Windows\CurrentVersion\RunNotification";
/// The entry in the list of installed applications.
const LISTED: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Zeph";
/// The installer leaves here what Windows knows it by.
const OWN: &str = r"Software\Zeph";
const PROGRAMS: u128 = 0xA77F5D77_2E2B_44C3_A6A2_ABA601054A51;

struct Places {
    program: PathBuf,
    app: PathBuf,
    launcher: PathBuf,
}

fn places() -> Places {
    let local = PathBuf::from(dirs::known(dirs::LOCAL).unwrap_or_else(|| dirs::text(&dirs::home().join("AppData/Local"))));
    let menu = PathBuf::from(dirs::known(PROGRAMS).unwrap_or_else(|| dirs::text(&dirs::home().join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs"))));
    Places { program: local.join("Programs/Zeph/zeph.exe"), app: menu.join("Zeph.lnk"), launcher: menu.join("Zeph Launcher.lnk") }
}

fn own_file() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|p| dirs::text(&p).into())
}

fn same(a: &Path, b: &Path) -> bool {
    dirs::text(a).eq_ignore_ascii_case(&dirs::text(b))
}

/// Whether the installer put it here, by what Windows knows that one by.
fn product() -> Option<String> {
    registry::string(User, OWN, "Product").filter(|p| p.starts_with('{'))
}

/// A program that runs cannot be written over or deleted, but it can get
/// another name.
fn aside(program: &Path) -> io::Result<()> {
    if !program.exists() {
        return Ok(());
    }
    let mut to = (0..).map(|n| program.with_file_name(format!("zeph-old{n}.exe")));
    std::fs::rename(program, to.find(|p| !p.exists()).unwrap_or_default())
}

/// The programs that were put aside, as far as there are any.
fn old_ones() -> Vec<PathBuf> {
    let old = |p: &PathBuf| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("zeph-old"));
    let all = places().program.parent().and_then(|d| std::fs::read_dir(d).ok());
    all.into_iter().flatten().flatten().map(|e| e.path()).filter(old).collect()
}

/// Delete those that nobody runs any more.
pub fn clear_old() {
    for p in old_ones() {
        let _ = std::fs::remove_file(p);
    }
}

/// This program, or the installed one if this one was replaced meanwhile.
pub fn program() -> PathBuf {
    own_file().filter(|p| p.is_file()).unwrap_or_else(|| places().program)
}

/// What can install Zeph: this program, also when it was just removed.
pub fn installer() -> PathBuf {
    let p = program();
    if p.is_file() { p } else { old_ones().pop().unwrap_or(p) }
}

/// Where the installed program is, or would be.
pub fn home_of_program() -> PathBuf {
    places().program
}

/// Whether this runs from the place it is installed in, and is not a file
/// that was fetched.
pub fn at_home() -> bool {
    own_file().is_none_or(|me| same(&me, &places().program))
}

/// How the installed program differs from this one: its version, unless both
/// are the same file.
pub fn other_build() -> Option<String> {
    let p = places().program;
    let me = own_file().filter(|m| m.is_file() && !same(m, &p))?;
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    if size(&me)? == size(&p)? && std::fs::read(&me).ok()? == std::fs::read(&p).ok()? {
        return None;
    }
    let o = Command::new(&p).arg("version").output().ok()?;
    Some(String::from_utf8_lossy(&o.stdout).trim().rsplit(' ').next().unwrap_or("").to_string())
}

pub fn installed() -> bool {
    let p = places();
    p.program.is_file() && p.app.is_file()
}

/// Whether the installed program is gone and this one can take its place.
/// Here the installer puts it back.
pub fn lost() -> bool {
    false
}

pub fn at_login() -> bool {
    // Turned off there, the first byte is odd.
    let off = registry::bytes(User, APPROVED, APP).and_then(|b| b.first().copied()).is_some_and(|b| b & 1 != 0);
    registry::string(User, RUN, APP).is_some() && !off
}

pub fn set_login(on: bool) -> io::Result<()> {
    if !on {
        registry::remove_value(User, RUN, APP);
        return Ok(());
    }
    let p = places().program;
    let program = if p.is_file() { p } else { program() };
    registry::remove_value(User, APPROVED, APP);
    write(User, RUN, APP, &format!("\"{}\" daemon", native(&program)))
}

fn native(p: &Path) -> String {
    backslashes(&p.to_string_lossy())
}

fn write(root: registry::Root, path: &str, name: &str, value: &str) -> io::Result<()> {
    if registry::set_string(root, path, name, value) { Ok(()) } else { Err(io::Error::other("the registry would not take it")) }
}

/// Install, and give the program that should now wait in the background.
pub fn setup() -> Option<PathBuf> {
    let p = places();
    let done = (|| -> io::Result<()> {
        // Someone who turned the start at login off keeps it off.
        let stays = engine::settings::Settings::load().get("launcher.stay") != Some("no");
        let login = stays && (registry::string(User, RUN, APP).is_some() || !p.app.is_file());
        if !own_file().is_some_and(|me| same(&me, &p.program)) {
            let me = std::fs::read(installer())?;
            let new = p.program.with_extension("new");
            std::fs::create_dir_all(p.program.parent().unwrap_or(Path::new("C:/")))?;
            std::fs::write(&new, me)?;
            aside(&p.program)?;
            std::fs::rename(&new, &p.program)?;
        }
        links::make(&p.app, &Link { program: &p.program, arguments: "settings", about: "Install, set up, update or remove Zeph Launcher", id: APP })?;
        links::make(&p.launcher, &Link { program: &p.program, arguments: "toggle", about: "Launch, search and quick tools", id: LAUNCHER })?;
        list(&p.program)?;
        if login && registry::string(User, RUN, APP).is_none() { set_login(true) } else { Ok(()) }
    })();
    if let Err(e) = done {
        eprintln!("zeph: could not set everything up: {e}");
        return None;
    }
    println!("Installed for you alone, in {}", dirs::short(&dirs::text(&p.program)));
    println!("\n`zeph settings` gives it a shortcut, and makes it your launcher.");
    println!("`zeph remove` takes all of this away again.");
    Some(p.program)
}

/// Have a newer version that was fetched take the place of this one. Its
/// installer ends all of Zeph, this too, and starts the launcher again; the
/// window is opened again if it asked. Whoever is still here after that was
/// not replaced.
pub fn renew(file: &Path, window: bool) -> Result<(), String> {
    let (file, x) = (native(file), native(&places().program));
    let open = if window { format!(" & start \"\" \"{x}\" settings update") } else { String::new() };
    let line = format!("/d /s /c \"start \"\" /wait msiexec /i \"{file}\" /qn /norestart & (if errorlevel 1 start \"\" \"{x}\" daemon){open}\"");
    let mut c = Command::new("cmd");
    // Not from the folder of the program, which may have to go.
    c.raw_arg(line).current_dir(slashes(&std::env::temp_dir().to_string_lossy()));
    sys::quietly(&mut c);
    Err("The new version was fetched, but could not be installed".into())
}

/// Stand among the applications that Windows can remove. The installer hides
/// the entry it gets from Windows, as that one would not ask our question.
fn list(program: &Path) -> io::Result<()> {
    let x = native(program);
    let size = std::fs::metadata(program).map_or(0, |m| m.len() / 1024) as u32;
    for (name, value) in [
        ("DisplayName", "Zeph".to_string()),
        ("DisplayVersion", crate::update::VERSION.to_string()),
        ("Publisher", "Zeph".to_string()),
        ("DisplayIcon", format!("{x},0")),
        ("InstallLocation", native(program.parent().unwrap_or(program))),
        ("UninstallString", format!("\"{x}\" uninstall")),
        ("QuietUninstallString", format!("\"{x}\" uninstall quiet")),
    ] {
        write(User, LISTED, name, &value)?;
    }
    for (name, value) in [("NoModify", 1), ("NoRepair", 1), ("EstimatedSize", size)] {
        registry::set_number(User, LISTED, name, value);
    }
    Ok(())
}

/// What `remove` leaves: history, what was learned, caches, and the settings
/// with their extensions. Those go to the bin, as someone may have written them.
/// In a folder of the user's own they stay.
pub fn erase() {
    let own = dirs::own();
    if !own.ends_with("Zeph") || !own.is_dir() {
        return;
    }
    for written in [own.join("settings"), own.join("extensions"), engine::settings::usual()] {
        let empty = written.is_dir() && std::fs::read_dir(&written).is_ok_and(|mut d| d.next().is_none());
        if !written.exists() || empty {
            continue;
        }
        if let Err(e) = engine::files::trash(&dirs::text(&written)) {
            // Better a folder that is left than work that is lost.
            return eprintln!("zeph: could not move {} to the bin: {e}", written.display());
        }
    }
    // Whoever was asked to end may still hold a file for a moment.
    for _ in 0..20 {
        match std::fs::remove_dir_all(&own) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => std::thread::sleep(std::time::Duration::from_millis(100)),
            _ => return,
        }
    }
    eprintln!("zeph: could not remove all of {}", own.display());
}

/// Take away all that makes Windows find it, and give back what it took.
pub fn take_out() {
    let p = places();
    rivals::undo();
    for f in [&p.app, &p.launcher] {
        let _ = std::fs::remove_file(f);
    }
    for path in [RUN, APPROVED] {
        registry::remove_value(User, path, APP);
    }
    registry::remove_value(User, TOLD, "StartupTNotiZeph");
    registry::remove(User, LISTED);
}

/// No package of Windows is in the way: the installer's is removed with it.
pub fn package() -> Option<crate::update::Package> {
    None
}

/// Says whether it is gone.
pub fn remove() -> bool {
    take_away();
    sweep();
    println!("Removed Zeph. Your clipboard history and what it learned are still in {}", dirs::short(&dirs::text(&dirs::own())));
    true
}

/// All of `remove` but the file of this program, which `sweep` deletes.
pub fn take_away() {
    take_out();
    let p = places().program;
    if let Err(e) = aside(&p) {
        eprintln!("zeph: could not remove {}: {e}", p.display());
    }
    if let Some(code) = product() {
        // Windows also has to forget what the installer told it.
        sys::quietly(Command::new("msiexec").args(["/x", &code, "/qn", "/norestart"]));
    }
    registry::remove(User, OWN);
    clear_old();
}

/// A program cannot delete itself while it runs. Something that Windows has
/// waits for the end of it, then deletes it and its folder.
pub fn sweep() {
    let p = places().program;
    let Some(dir) = p.parent().filter(|d| d.is_dir()) else { return };
    let d = native(dir);
    let line = format!("/d /c for /l %i in (1,1,3600) do (del /f /q \"{d}\\zeph-old*.exe\" 2>nul & if not exist \"{d}\\zeph-old*.exe\" (rmdir \"{d}\" 2>nul & exit) else ping -n 2 127.0.0.1 >nul)");
    let mut c = Command::new("cmd");
    c.raw_arg(line).current_dir(slashes(&std::env::temp_dir().to_string_lossy()));
    let _ = sys::spawn_detached(sys::windowless(&mut c));
}
