//! Where things live on Windows: all that is ours in one folder, so that one
//! folder is all there is to remove.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use sys::windows::{Guid, backslashes, com, slashes};

#[link(name = "shell32", kind = "raw-dylib")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(id: *const Guid, flags: u32, user: isize, out: *mut *mut u16) -> i32;
}

/// A folder that Windows knows by a number, wherever the user moved it.
pub fn known(id: u128) -> Option<String> {
    let id = Guid::new(id);
    com::text_out(|p| unsafe { SHGetKnownFolderPath(&id, 0, 0, p) }).map(|p| slashes(&p))
}

pub const LOCAL: u128 = 0xF1B32785_6FBA_4FCF_9D55_7B8E7F157091;
pub const ROAMING: u128 = 0x3EB685DB_65F9_4CF6_A03A_E3EF65729F3D;

pub fn home() -> PathBuf {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| std::env::home_dir().map_or("C:/".into(), |h| text(&h).into())).clone()
}

/// The folder with everything we keep.
pub fn own() -> PathBuf {
    static OWN: OnceLock<PathBuf> = OnceLock::new();
    OWN.get_or_init(|| match std::env::var("ZEPH_HOME") {
        Ok(h) if !h.is_empty() => slashes(&h).into(),
        _ if carried().is_some_and(|d| d.is_dir()) => carried().unwrap_or_default(),
        _ => PathBuf::from(known(LOCAL).unwrap_or_else(|| text(&home().join("AppData/Local")))).join("Zeph"),
    })
    .clone()
}

/// The folder beside the program that makes it portable: while it is there,
/// all that Zeph keeps goes in it.
fn carried() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    Some(PathBuf::from(text(&me)).with_file_name("zeph-data"))
}

/// Our own state: usage, clipboard, colours.
pub fn state() -> PathBuf {
    made(own().join("State"))
}

pub fn cache() -> PathBuf {
    made(own().join("Cache"))
}

/// Where the settings are: at the same place as on other systems, so that one
/// folder of them does for all.
pub fn chosen() -> PathBuf {
    let set = std::env::var("ZEPH_HOME").is_ok_and(|h| !h.is_empty());
    if set || carried().is_some_and(|d| d.is_dir()) { own() } else { home().join(".config/zeph") }
}

/// Where they were in versions up to 0.7.8.
pub fn chosen_before() -> PathBuf {
    own()
}

fn made(p: PathBuf) -> PathBuf {
    let _ = private(&p);
    p
}

/// Make a folder. What is in the user's own ones only they can look into.
pub fn private(p: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(p)
}

/// A new file that only the user can read, as all in these folders.
pub fn private_file(p: &Path) -> std::io::Result<File> {
    File::create(p)
}

/// A path as text.
pub fn text(p: &Path) -> String {
    slashes(&p.to_string_lossy())
}

/// A path as this system writes it.
pub fn native(p: &str) -> String {
    // The folder of a whole drive ends with one, all others don't.
    if p.ends_with(':') { format!("{p}\\") } else { backslashes(p) }
}

/// The opposite: a path as it is written here.
pub fn ours(p: &str) -> String {
    slashes(p)
}
