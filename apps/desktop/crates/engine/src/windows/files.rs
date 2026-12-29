//! Where files are: the user's folders, pinned ones and drives, what was
//! opened lately, and the Recycle Bin.

use super::dirs::{ROAMING, known, native};
use super::shell::{Item as Thing, TARGET};
use crate::dirs;
use crate::files::{Changed, Item, Mark, Place};
use std::fs::DirEntry;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use sys::windows::{slashes, wide};
use sys::windows::journal::Journal;

/// What the bin is called here.
pub const BIN: &str = "Recycle Bin";
const BIN_PATH: &str = "shell:RecycleBinFolder";

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
}

const NETWORK: u32 = 4;

/// Each with whether it is on this computer.
fn every_drive() -> Vec<(Place, bool)> {
    let Some(computer) = Thing::named("shell:MyComputerFolder") else { return Vec::new() };
    let drives = computer.children().into_iter().filter_map(|d| {
        let id = d.id();
        let path = id.strip_suffix(":\\").filter(|l| l.len() == 1)?;
        let sort = unsafe { GetDriveTypeW(wide(&id).as_ptr()) };
        // An empty drive for discs has nothing to show.
        (sort == NETWORK || Path::new(&id).is_dir()).then(|| (Place { name: d.name(), path: format!("{path}:"), icon: "drive-harddisk" }, sort != NETWORK))
    });
    drives.collect()
}

pub fn drives() -> Vec<Place> {
    every_drive().into_iter().map(|d| d.0).collect()
}

/// What is above every folder: the drives.
pub fn top() -> Option<Vec<Item>> {
    Some(drives().into_iter().map(|d| Item { path: d.path, name: d.name, dir: true }).collect())
}

/// The folders to list every file of, the first one last.
pub fn roots() -> Vec<PathBuf> {
    let var = |name: &str| std::env::var(name).ok().map(|p| PathBuf::from(slashes(&p)));
    let own = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let mut v = vec![PathBuf::from(format!("{own}/"))];
    v.extend(every_drive().into_iter().filter(|d| d.1 && !d.0.path.eq_ignore_ascii_case(&own)).map(|d| PathBuf::from(d.0.path + "/")));
    // Hidden, but programs are in them, and what those share.
    v.extend(var("ProgramData"));
    v.push(dirs::home().join("AppData/Local/Programs"));
    v.push(dirs::home());
    v.into_iter().map(|p| PathBuf::from(dirs::text(&p))).collect()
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
/// its own files under made-up names, and its leftovers.
pub fn noise(path: &str) -> bool {
    on_drive(path, &["/Windows/WinSxS", "/Windows/servicing", "/Windows/SystemApps", "/Windows/assembly", "/Windows/Prefetch", "/Windows/Temp", "/Windows/Logs", "/Windows/SoftwareDistribution", "/Windows/System32/CatRoot", "/Windows/System32/DriverStore", "/ProgramData/Package Cache", "/ProgramData/Packages"])
}

/// Whether a folder belongs to Windows or to programs, not to the user.
pub fn programs(dir: &str) -> bool {
    on_drive(dir, &["/Windows", "/Program Files", "/Program Files (x86)", "/ProgramData", "/PerfLogs", "/inetpub"]) || dir.contains("/AppData/")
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
        let far = unsafe { GetDriveTypeW(wide(&native(&p[..p.len().min(3)])).as_ptr()) } == NETWORK;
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
        crate::net::tidy(file.parent()?, 100);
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
        assert!(programs("C:/Windows") && programs("D:/program files/Game/data") && programs("C:/ProgramData/x"));
        assert!(!programs("C:/Users/Ada") && !programs("C:/Windows old") && !programs("D:/Music") && !programs("C:/"));
        assert!(noise("C:/Windows/WinSxS") && noise("C:/windows/temp/x") && !noise("C:/Windows/System32/drivers/etc"));
        let roots = roots();
        assert!(roots.last() == Some(&dirs::home()) && roots.iter().all(|r| dirs::text(r) == r.to_string_lossy()));
        assert!(roots.iter().any(|r| drive(&r.to_string_lossy()) == "C:/"));
    }
}
