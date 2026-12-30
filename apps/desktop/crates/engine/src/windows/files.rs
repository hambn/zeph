//! Where files are: the user's folders, pinned ones and drives, what was
//! opened lately, and the Recycle Bin.

use super::dirs::{ROAMING, known, native};
use super::shell::{Item as Thing, TARGET};
use crate::dirs;
use crate::files::{Changed, Item, Mark, Place, Root, Roots, Tells, guest};
use std::fs::{DirEntry, File, Metadata};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::UNIX_EPOCH;
use sys::windows::journal::Journal;
use sys::windows::{slashes, text, wide};

/// What the bin is called here.
pub const BIN: &str = "Recycle Bin";
const BIN_PATH: &str = "shell:RecycleBinFolder";

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetLogicalDrives() -> u32;
    fn GetVolumeInformationW(root: *const u16, name: *mut u16, name_len: u32, number: *mut u32, longest: *mut u32, flags: *mut u32, sort: *mut u16, sort_len: u32) -> i32;
}

const REMOVABLE: u32 = 2;
const FIXED: u32 = 3;
const NETWORK: u32 = 4;
const DISC: u32 = 5;
const MEMORY: u32 = 6;

pub fn drives() -> Vec<Place> {
    let Some(computer) = Thing::named("shell:MyComputerFolder") else { return Vec::new() };
    let drives = computer.children().into_iter().filter_map(|d| {
        // "C:" or "C:\", depending on the Windows.
        let id = d.id();
        let path = id.trim_end_matches('\\').strip_suffix(':').filter(|l| l.len() == 1)?;
        let root = format!("{path}:\\");
        let sort = unsafe { GetDriveTypeW(wide(&root).as_ptr()) };
        // An empty drive for discs has nothing to show.
        (sort == NETWORK || Path::new(&root).is_dir()).then(|| Place { name: d.name(), path: format!("{path}:"), icon: "drive-harddisk" })
    });
    drives.collect()
}

/// What is above every folder: the drives.
pub fn top() -> Option<Vec<Item>> {
    Some(drives().into_iter().map(|d| Item { path: d.path, name: d.name, dir: true }).collect())
}

/// How a drive tells that something came or went. None when nothing can be
/// read there, as from one that is locked.
fn tells(drive: &str) -> Option<Tells> {
    let mut sort = [0u16; 32];
    let ok = unsafe { GetVolumeInformationW(wide(&native(drive)).as_ptr(), null_mut(), 0, null_mut(), null_mut(), null_mut(), sort.as_mut_ptr(), sort.len() as u32) };
    if ok == 0 {
        return None;
    }
    Some(match text(&sort).as_str() {
        _ if Journal::of(drive).is_some() => Tells::Drive,
        "NTFS" | "ReFS" | "UDF" | "CDFS" => Tells::Time,
        _ => Tells::Nothing,
    })
}

/// The places to list every file of: the drives of this computer, and last
/// the user's own folder.
pub fn roots() -> Roots {
    let home = dirs::text(&dirs::home());
    let here = |l: &u32| unsafe { GetLogicalDrives() } >> l & 1 == 1;
    let mut all = Vec::new();
    for l in (0..26u32).filter(here) {
        let path = format!("{}:/", (b'A' + l as u8) as char);
        let sort = unsafe { GetDriveTypeW(wide(&native(&path)).as_ptr()) };
        if [REMOVABLE, FIXED, DISC, MEMORY].contains(&sort) && let Some(tells) = tells(&path) {
            all.push(Root { path, tells, own: true });
        }
    }
    let on = all.iter().find(|r| r.path.eq_ignore_ascii_case(drive(&home))).map_or(Tells::Time, |r| r.tells);
    all.push(Root { path: home, tells: on, own: true });
    Roots { all, stops: Vec::new() }
}

/// The drive a folder is on: "C:/".
pub fn drive(root: &str) -> &str {
    root.get(..3).unwrap_or(root)
}

/// How far the drive's notes go now, if it keeps any.
pub fn mark(drive: &str) -> Option<Mark> {
    Journal::of(drive).map(|j| (j.id, j.next))
}

/// In which folders names came and went since then. None when that is not
/// known any more.
pub fn changed(drive: &str, mark: &mut Mark, out: &mut Changed) -> Option<()> {
    let j = Journal::of(drive)?;
    let changes = j.since(mark.0, mark.1)?;
    // As it is written in the list, which may differ in capitals.
    let home = dirs::text(&dirs::home());
    let path = |id: u64| {
        let p = j.path(id)?;
        Some(match p.get(..home.len()) {
            Some(h) if h.eq_ignore_ascii_case(&home) => home.clone() + &p[home.len()..],
            _ => p,
        })
    };
    out.folders.extend(changes.folders.into_iter().filter_map(path));
    out.new.extend(changes.new.into_iter().filter_map(path));
    mark.1 = j.next;
    Some(())
}

/// Whether a path is one of these folders on its drive, or in one.
fn on_drive(path: &str, tops: &[&str]) -> bool {
    path.get(2..).is_some_and(|p| tops.iter().any(|t| p.get(..t.len()).is_some_and(|h| h.eq_ignore_ascii_case(t)) && matches!(p.as_bytes().get(t.len()), None | Some(b'/'))))
}

/// Whether a folder holds only what Windows keeps for itself: spare copies of
/// its own files under made-up names, its leftovers, and a link to every file
/// that was opened, which would be found next to the file.
pub fn noise(path: &str) -> bool {
    on_drive(path, &["/$Recycle.Bin", "/System Volume Information", "/$WinREAgent", "/$SysReset", "/Windows/WinSxS", "/Windows/servicing", "/Windows/SystemApps", "/Windows/assembly", "/Windows/Prefetch", "/Windows/Temp", "/Windows/Logs", "/Windows/SoftwareDistribution", "/Windows/System32/CatRoot", "/Windows/System32/DriverStore", "/ProgramData/Package Cache", "/ProgramData/Packages"])
        || path.ends_with("/AppData/Local/Temp")
        || path.ends_with("/AppData/Roaming/Microsoft/Windows/Recent")
        || path.ends_with("/AppData/Roaming/Microsoft/Office/Recent")
}

/// Folders on a drive that belong to Windows or to programs.
const TOPS: [&str; 7] = ["Windows", "Windows.old", "Program Files", "Program Files (x86)", "ProgramData", "PerfLogs", "inetpub"];

/// Whether a folder is one that belongs to Windows or to programs. What is in
/// it does too.
pub fn system(path: &str) -> bool {
    path.get(1..3) == Some(":/") && path.get(3..).is_some_and(|p| TOPS.iter().any(|t| t.eq_ignore_ascii_case(p))) || path.ends_with("/AppData")
}

/// Whether a folder with this name can be one.
pub fn system_name(name: &str) -> bool {
    name == "AppData" || TOPS.iter().any(|t| t.eq_ignore_ascii_case(name))
}

/// Whether a folder of the system holds what people set there. Most of what
/// Microsoft keeps among it is not.
pub fn set(path: &str) -> bool {
    let Some(low) = path.get(1..).filter(|p| p.starts_with(":/")).map(|p| p[2..].to_lowercase()) else { return false };
    let below = |d: &str| low.strip_prefix(d).is_some_and(|r| r.is_empty() || r.starts_with('/'));
    below("windows/system32/drivers/etc") || below("programdata") && !below("programdata/microsoft") && !below("programdata/package cache")
}

/// The files of a Linux inside this Windows are lists of their own.
pub fn more_lists(base: &Path, which: &str) -> Vec<String> {
    guest::lists(base, which)
}

/// List the files of each such Linux again, if it runs. Whether one did.
pub fn list_guests(all: bool) -> bool {
    super::wsl::list(&dirs::cache(), all)
}

/// Whether looking at a file would start something that is asleep.
pub fn asleep(path: &str) -> bool {
    super::wsl::has(path)
}

/// Open a file to read it.
pub fn open(path: &str) -> std::io::Result<File> {
    File::open(path)
}

/// Whether what is in a file is somewhere else, such as in OneDrive, and
/// fetched when it is read.
pub fn away(m: &Metadata) -> bool {
    const OFFLINE: u32 = 0x1000;
    const FETCHED_ON_OPEN: u32 = 0x4_0000;
    const FETCHED_ON_READ: u32 = 0x40_0000;
    m.file_attributes() & (OFFLINE | FETCHED_ON_OPEN | FETCHED_ON_READ) != 0
}

pub fn places() -> Vec<Place> {
    let home = dirs::text(&dirs::home());
    let mut v = vec![Place { name: "Home".into(), path: home.clone(), icon: "user-home" }];
    for (id, name, icon) in [
        (0xB4BFCC3A_DB2C_424C_B029_7FE99A87C641, "Desktop", "user-desktop"),
        (0xFDD39AD0_238F_46AF_ADB4_6C85480369C7, "Documents", "folder-documents"),
        (0x374DE290_123F_4565_9164_39C4925E467B, "Downloads", "folder-download"),
        (0x4BD8D571_6D19_48D3_BE97_422220080E43, "Music", "folder-music"),
        (0x33E28130_4E1E_4676_835A_98395C3BC3BB, "Pictures", "folder-pictures"),
        (0x18989B1D_99B5_455B_841C_AB7C74E4DDFC, "Videos", "folder-videos"),
    ] {
        if let Some(path) = known(id).filter(|p| *p != home && Path::new(p).is_dir()) {
            v.push(Place { name: name.into(), path, icon });
        }
    }
    // What is pinned in Explorer, among the folders it shows first.
    for f in Thing::named("shell:::{3936E9E4-D92C-4EEE-A85A-BC16D5EA0819}").map(|q| q.children()).unwrap_or_default() {
        let path = slashes(&f.id());
        if path.contains(":/") && !v.iter().any(|p| p.path == path) && Path::new(&path).is_dir() {
            v.push(Place { name: f.name(), path, icon: "folder" });
        }
    }
    v.extend(drives());
    v.push(Place { name: BIN.into(), path: BIN_PATH.into(), icon: "user-trash" });
    v.push(Place { name: "This PC".into(), path: "/".into(), icon: "computer" });
    v
}

/// Files opened lately, newest first, and when.
pub fn recent(limit: usize) -> Vec<(Item, u64)> {
    let Some(dir) = known(ROAMING) else { return Vec::new() };
    let mut v: Vec<(u64, PathBuf)> = std::fs::read_dir(Path::new(&dir).join("Microsoft/Windows/Recent"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "lnk"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs(), e.path())))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<(Item, u64)> = Vec::new();
    for (t, link) in v {
        if out.len() >= limit {
            break;
        }
        let Some(p) = Thing::named(&dirs::text(&link)).and_then(|l| l.text(&TARGET)).map(|p| slashes(&p)) else { continue };
        let away = !p.contains(":/") || p.contains("/AppData/") || out.iter().any(|i| i.0.path == p);
        // A drive on the network that is gone would keep us waiting.
        let far = unsafe { GetDriveTypeW(wide(&native(p.get(..3).unwrap_or(""))).as_ptr()) } == NETWORK;
        if !away && !far {
            if let Ok(m) = std::fs::metadata(&p) {
                out.push((Item::new(p, m.is_dir()), t));
            }
        }
    }
    out
}

#[repr(C)]
struct Operation {
    window: isize,
    what: u32,
    from: *const u16,
    to: *const u16,
    flags: u16,
    stopped: i32,
    names: usize,
    title: *const u16,
}

#[link(name = "shell32", kind = "raw-dylib")]
unsafe extern "system" {
    fn SHFileOperationW(op: *mut Operation) -> i32;
    fn SHEmptyRecycleBinW(window: isize, root: *const u16, flags: u32) -> i32;
}

/// Move to the Recycle Bin, so it can be restored.
pub fn trash(path: &str) -> std::io::Result<()> {
    std::fs::symlink_metadata(path)?;
    // A list of names, which ends with an empty one.
    let mut from = wide(&native(path));
    from.push(0);
    // Without a word, but still a warning when the bin cannot take it.
    let mut op = Operation { window: 0, what: 3, from: from.as_ptr(), to: std::ptr::null(), flags: 0x4 | 0x10 | 0x40 | 0x400 | 0x4000, stopped: 0, names: 0, title: std::ptr::null() };
    match unsafe { SHFileOperationW(&mut op) } {
        0 if op.stopped == 0 => Ok(()),
        0 => Err(std::io::Error::other("it was left where it is")),
        5 | 0x78 => Err(std::io::ErrorKind::PermissionDenied.into()),
        32 => Err(std::io::Error::other("a program is using it")),
        e => Err(std::io::Error::other(format!("Windows says {e:#x}"))),
    }
}

/// Empty the bin of every drive. Whether something can do that here.
pub fn empty_trash() -> bool {
    std::thread::spawn(|| {
        sys::windows::com::begin();
        unsafe { SHEmptyRecycleBinW(0, std::ptr::null(), 7) }
    });
    true
}

/// A look at what is in a file, as Explorer shows it.
pub fn thumbnail(path: &str, size: u32) -> Option<PathBuf> {
    let when = std::fs::metadata(path).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis();
    let size = size.clamp(96, 1024);
    let file = dirs::cache().join("looks").join(crate::md5::hex(format!("{path}\n{when}\n{size}").as_bytes()));
    if !file.is_file() {
        let p = Thing::named(path)?.picture(size, true)?;
        if !super::icons::keep(&file, &p) {
            return None;
        }
        crate::room::tidy(file.parent()?, 100, crate::room::LOOKS);
    }
    Some(file)
}

/// Whether Explorer leaves it out.
pub fn hidden(e: &DirEntry, name: &str) -> bool {
    const HIDDEN: u32 = 2;
    const SYSTEM: u32 = 4;
    name.starts_with('.') || e.metadata().is_ok_and(|m| m.file_attributes() & (HIDDEN | SYSTEM) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_a_folder_is() {
        assert!(system("C:/Windows") && system("D:/program files") && system("C:/ProgramData") && system("C:/Users/Ada/AppData"));
        assert!(!system("C:/Users/Ada") && !system("C:/Windows old") && !system("D:/Music") && !system("C:/") && !system("C:/Work/Windows"));
        assert!(noise("C:/Windows/WinSxS") && noise("C:/windows/temp/x") && !noise("C:/Windows/System32/drivers/etc"));
        assert!(noise("C:/Users/Ada/AppData/Roaming/Microsoft/Windows/Recent") && !noise("C:/Users/Ada/Documents/Recent"));
    }

    #[test]
    fn every_drive_is_listed() {
        let r = roots().all;
        assert_eq!(r.last().unwrap().path, dirs::text(&dirs::home()));
        assert!(r.iter().any(|r| r.path == "C:/" && r.tells == Tells::Drive), "{r:?}");
        assert!(r[..r.len() - 1].iter().all(|r| drives().iter().any(|d| r.path == format!("{}/", d.path))), "{r:?}");
    }
}
