//! Where files are: the user's folders, bookmarks and drives, what was opened
//! lately, and the trash.

use crate::files::{Changed, Item, Mark, Place, Root, Roots, SET, SYSTEM, Tells};
use crate::{dirs, web};
use std::fs::{DirEntry, File, Metadata};
use std::io::Write;
use std::path::{Path, PathBuf};

/// What the bin is called here.
pub const BIN: &str = "trash";

/// Drives that somebody plugged in or gave a place of their own.
pub fn drives() -> Vec<Place> {
    let place = |at: &str| ["/run/media/", "/media/", "/mnt/"].iter().any(|t| at.starts_with(t));
    mounts(&std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default())
        .into_iter()
        .filter(|m| place(&m.at))
        .map(|m| Place { name: dirs::name(&m.at).to_string(), path: m.at, icon: "drive-harddisk" })
        .collect()
}

/// What is above every folder, where that is not a folder itself.
pub fn top() -> Option<Vec<Item>> {
    None
}

/// Something that is mounted.
#[derive(Clone, Debug)]
struct Mount {
    /// Which drive, and which folder on it.
    drive: String,
    root: String,
    at: String,
    sort: String,
}

fn mounts(info: &str) -> Vec<Mount> {
    let mut out: Vec<Mount> = Vec::new();
    for l in info.lines() {
        let f: Vec<&str> = l.split(' ').collect();
        let Some(sort) = f.iter().position(|w| *w == "-").and_then(|i| f.get(i + 1)) else { continue };
        let plain = |s: &str| s.replace("\\040", " ").replace("\\011", "\t").replace("\\134", "\\");
        let m = Mount { drive: f[2].into(), root: plain(f[3]), at: plain(f[4]), sort: sort.to_string() };
        // What is mounted over another hides it.
        out.retain(|o| o.at != m.at);
        out.push(m);
    }
    out
}

/// Real drives, as they are formatted.
const LOCAL: [&str; 24] = ["btrfs", "ext4", "ext3", "ext2", "xfs", "f2fs", "bcachefs", "zfs", "jfs", "reiserfs", "nilfs2", "ntfs", "ntfs3", "fuseblk", "vfat", "msdos", "exfat", "hfs", "hfsplus", "apfs", "udf", "iso9660", "ufs", "fuse.ntfs-3g"];
/// Those that other systems change without giving the folder another time.
const SILENT: [&str; 3] = ["vfat", "msdos", "exfat"];

/// The places to list every file of, the user's own the last one.
pub fn roots() -> Roots {
    let home = dirs::text(&dirs::home());
    let mut r = roots_of(&std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default(), &home);
    // Reached by another name as well: it is not to be listed twice.
    if let Ok(real) = std::fs::canonicalize(&home).map(|p| dirs::text(&p))
        && real != home {
            r.stops.push(real);
        }
    r
}

fn roots_of(info: &str, home: &str) -> Roots {
    let below = |p: &str, top: &str| p == top || top == "/" || p.strip_prefix(top).is_some_and(|r| r.starts_with('/'));
    let all = mounts(info);
    let given = |m: &Mount| ["/run/media/", "/media/", "/mnt/"].iter().any(|t| m.at.starts_with(t)) && !["autofs", "tmpfs"].contains(&m.sort.as_str());
    let (mut real, others): (Vec<Mount>, Vec<Mount>) = all.into_iter().partition(|m| m.at == "/" || LOCAL.contains(&m.sort.as_str()) || given(m));
    let mut stops: Vec<String> = others.into_iter().map(|m| m.at).collect();
    // The same files may be seen in several places: a part of a drive that is
    // mounted again, or all of one whose parts are mounted. What is known best
    // is taken first: the user's home, the system, then small parts.
    let parts = |m: &Mount| m.root.split('/').filter(|p| !p.is_empty()).count();
    real.sort_by_key(|m| if m.at == "/" { (1, 0) } else if below(home, &m.at) { (0, 0) } else { (2, usize::MAX - parts(m)) });
    let mut kept: Vec<Mount> = Vec::new();
    for m in real {
        let twins = || kept.iter().filter(|k| k.drive == m.drive);
        if twins().any(|k| below(&m.root, &k.root)) {
            stops.push(m.at);
            continue;
        }
        stops.extend(twins().filter(|k| below(&k.root, &m.root)).map(|k| format!("{}/{}", m.at.trim_end_matches('/'), k.root[m.root.len()..].trim_start_matches('/'))));
        kept.push(m);
    }
    let tells = |m: &Mount| match m.sort.as_str() {
        s if SILENT.contains(&s) => Tells::Nothing,
        s if LOCAL.contains(&s) || m.at == "/" => Tells::Time,
        _ => Tells::Far,
    };
    let on = kept.iter().filter(|m| below(home, &m.at)).max_by_key(|m| m.at.len()).map_or(Tells::Time, tells);
    let mut v: Vec<Root> = kept.iter().filter(|m| m.at != home).map(|m| Root { path: m.at.clone(), tells: tells(m), own: !below_system(&m.at) }).collect();
    v.push(Root { path: home.into(), tells: on, own: true });
    Roots { all: v, stops }
}

/// What a folder that is listed is on. Here every one stands for itself.
pub fn drive(root: &str) -> &str {
    root
}

/// Nothing here tells an ordinary program what changed while it did not look,
/// but every folder has a time.
pub fn mark(_: &str) -> Option<Mark> {
    None
}

pub fn changed(_: &str, _: &mut Mark, _: &mut Changed) -> Option<()> {
    None
}

/// Whether a folder holds only what a program can make sense of, or a link to
/// every file that was opened.
pub fn noise(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or("");
    path.ends_with("/.local/share/Trash") || path.ends_with("/.local/share/RecentDocuments") || name.starts_with(".Trash-") || name == "lost+found"
        || ["/timeshift", "/ostree", "/sysroot", "/var/lib/docker", "/var/lib/containers", "/var/lib/snapd/snaps"].contains(&path)
        || path.ends_with("/containers/storage/overlay")
}

/// Whether a folder is one that belongs to the system. What is in it does too.
pub fn system(path: &str) -> bool {
    path.strip_prefix('/').is_some_and(|p| SYSTEM.contains(&p))
}

/// Whether a folder with this name can be one.
pub fn system_name(name: &str) -> bool {
    SYSTEM.contains(&name)
}

/// Whether a folder is anywhere in the system.
pub fn below_system(path: &str) -> bool {
    path.split('/').nth(1).is_some_and(|p| SYSTEM.contains(&p))
}

/// Whether a folder of the system holds what people set there.
pub fn set(path: &str) -> bool {
    path.strip_prefix('/').is_some_and(|p| SET.iter().any(|s| p.strip_prefix(s).is_some_and(|r| r.is_empty() || r.starts_with('/'))))
}

/// Systems inside this one, whose files are listed in another way.
pub fn more_lists(_: &Path, _: &str) -> Vec<String> {
    Vec::new()
}

pub fn list_guests(_: bool) -> bool {
    false
}

/// Whether looking at a file would start something that is asleep.
pub fn asleep(_: &str) -> bool {
    false
}

/// Open a file to read it, without waiting for one that others write into.
pub fn open(path: &str) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    const DONT_WAIT: i32 = if cfg!(target_os = "linux") { 0o4000 } else { 4 };
    std::fs::OpenOptions::new().read(true).custom_flags(DONT_WAIT).open(path)
}

/// Whether what is in a file is somewhere else, and fetched when it is read.
pub fn away(_: &Metadata) -> bool {
    false
}

pub fn places() -> Vec<Place> {
    let home = dirs::home().to_string_lossy().into_owned();
    let mut v = vec![Place { name: "Home".into(), path: home.clone(), icon: "user-home" }];
    let set = std::fs::read_to_string(dirs::config().join("user-dirs.dirs")).unwrap_or_default();
    for (key, name, icon) in [
        ("DESKTOP", "Desktop", "user-desktop"),
        ("DOCUMENTS", "Documents", "folder-documents"),
        ("DOWNLOAD", "Downloads", "folder-download"),
        ("MUSIC", "Music", "folder-music"),
        ("PICTURES", "Pictures", "folder-pictures"),
        ("VIDEOS", "Videos", "folder-videos"),
    ] {
        let path = set
            .lines()
            .find_map(|l| l.strip_prefix(&format!("XDG_{key}_DIR=")))
            .map(|p| p.trim_matches('"').replace("$HOME", &home))
            .unwrap_or_else(|| format!("{home}/{name}"));
        if path.trim_end_matches('/') != home && Path::new(&path).is_dir() {
            v.push(Place { name: name.into(), path, icon });
        }
    }
    // The file manager's own bookmarks.
    let xml = std::fs::read_to_string(dirs::data_home().join("user-places.xbel")).unwrap_or_default();
    for b in xml.split("<bookmark ").skip(1) {
        let (Some(h), Some(t)) = (between(b, "href=\"file://", "\""), between(b, "<title>", "</title>")) else { continue };
        let path = web::decode(&unescape(h));
        if path != "/" && !v.iter().any(|p| p.path.trim_end_matches('/') == path.trim_end_matches('/')) && Path::new(&path).is_dir() {
            v.push(Place { name: unescape(t), path, icon: "folder" });
        }
    }
    v.extend(drives());
    let trash = dirs::data_home().join("Trash/files");
    if trash.is_dir() {
        v.push(Place { name: "Trash".into(), path: trash.to_string_lossy().into_owned(), icon: "user-trash" });
    }
    v.push(Place { name: "Computer".into(), path: "/".into(), icon: "computer" });
    v
}

fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    s.split_once(a)?.1.split_once(b).map(|p| p.0)
}

fn unescape(s: &str) -> String {
    s.replace("&apos;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// Files opened lately, newest first, and when.
pub fn recent(limit: usize) -> Vec<(Item, u64)> {
    let xml = std::fs::read_to_string(dirs::data_home().join("recently-used.xbel")).unwrap_or_default();
    let mut v: Vec<(String, String)> = xml
        .split("<bookmark ")
        .skip(1)
        .filter_map(|b| Some((between(b, "modified=\"", "\"")?.to_string(), web::decode(&unescape(between(b, "href=\"file://", "\"")?)))))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<(Item, u64)> = Vec::new();
    for (t, p) in v {
        let hidden = p.contains("/.") || p.starts_with("/tmp/");
        if out.len() < limit && !hidden && !out.iter().any(|i| i.0.path == p) {
            if let Ok(m) = std::fs::metadata(&p) {
                out.push((Item::new(p, m.is_dir()), crate::time::stamp(&t)));
            }
        }
    }
    out
}

/// Move to the trash as the desktop does, so it can be restored.
pub fn trash(path: &str) -> std::io::Result<()> {
    let base = dirs::data_home().join("Trash");
    std::fs::create_dir_all(base.join("files"))?;
    std::fs::create_dir_all(base.join("info"))?;
    let name = Item::new(path.into(), false).name;
    let (stem, ext) = name.rsplit_once('.').filter(|s| !s.0.is_empty()).map_or((name.clone(), String::new()), |(a, b)| (a.into(), format!(".{b}")));
    for n in 0..1000 {
        let to = if n == 0 { name.clone() } else { format!("{stem} {n}{ext}") };
        let info = base.join("info").join(format!("{to}.trashinfo"));
        let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).open(&info) else { continue };
        let when = crate::time::Local::now().iso();
        write!(f, "[Trash Info]\nPath={}\nDeletionDate={when}\n", web::encode_path(path))?;
        let done = std::fs::rename(path, base.join("files").join(&to));
        if done.is_err() {
            let _ = std::fs::remove_file(info);
        }
        return done;
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// Empty the trash, by whichever program here can. Whether there is one.
pub fn empty_trash() -> bool {
    let with = [["gio", "trash", "--empty"].as_slice(), &["ktrash6", "--empty"], &["ktrash", "--empty"]].into_iter().find(|l| crate::apps::runs(l[0]));
    with.is_some_and(|l| sys::spawn_detached(std::process::Command::new(l[0]).args(&l[1..])).is_ok())
}

/// A thumbnail another program already made for this file.
pub fn thumbnail(path: &str, _size: u32) -> Option<PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    let uri = format!("file://{}", web::encode_path(real.to_str()?));
    let name = crate::md5::hex(uri.as_bytes()) + ".png";
    let base = dirs::cache().parent()?.join("thumbnails");
    ["x-large", "xx-large", "large", "normal"].iter().map(|s| base.join(s).join(&name)).find(|p| p.is_file())
}

/// Whether file managers leave it out.
pub fn hidden(_: &DirEntry, name: &str) -> bool {
    name.starts_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drive_is_listed_once() {
        let info = "41 1 0:35 /@ / rw shared:1 - btrfs /dev/nvme1n1p2 rw
40 41 0:9 / /dev rw - devtmpfs devtmpfs rw
52 41 0:30 / /run rw shared:12 - tmpfs tmpfs rw
64 41 0:35 /@srv /srv rw - btrfs /dev/nvme1n1p2 rw
65 41 0:35 /@home /home rw - btrfs /dev/nvme1n1p2 rw
66 41 0:35 / /btrfs rw - btrfs /dev/nvme1n1p2 rw
67 41 0:35 /@home/ada/Music /music rw - btrfs /dev/nvme1n1p2 rw
68 41 0:35 /@log /var/log rw - btrfs /dev/nvme1n1p2 rw
70 52 8:1 / /run/media/ada/My\\040stick rw - vfat /dev/sda1 rw
71 41 8:17 / /data rw - ext4 /dev/sdb1 rw
72 41 0:77 / /mnt/nas rw - nfs4 nas:/ rw
73 41 0:78 / /home/ada/cloud rw - fuse.rclone cloud rw
74 41 0:79 / /mnt/auto rw - autofs auto rw
";
        let r = roots_of(info, "/home/ada");
        let v: Vec<(&str, Tells, bool)> = r.all.iter().map(|r| (r.path.as_str(), r.tells, r.own)).collect();
        assert_eq!(v, [
            ("/home", Tells::Time, true),
            ("/", Tells::Time, true),
            ("/srv", Tells::Time, true),
            ("/var/log", Tells::Time, false),
            ("/btrfs", Tells::Time, true),
            ("/run/media/ada/My stick", Tells::Nothing, true),
            ("/data", Tells::Time, true),
            ("/mnt/nas", Tells::Far, true),
            ("/home/ada", Tells::Time, true),
        ]);
        for s in ["/dev", "/run", "/music", "/home/ada/cloud", "/mnt/auto", "/btrfs/@", "/btrfs/@home", "/btrfs/@srv", "/btrfs/@log"] {
            assert!(r.stops.iter().any(|x| x == s), "{s}");
        }
        // A computer that does not say.
        assert_eq!(roots_of("", "/home/ada").all.len(), 1);
    }

    #[test]
    fn whose_a_folder_is() {
        assert!(system("/usr") && !system("/usr/share") && !system("/home") && below_system("/var/log") && !below_system("/home/usr"));
        assert!(noise("/home/ada/.local/share/Trash") && noise("/data/.Trash-1000") && !noise("/home/ada/Trash"));
    }
}
