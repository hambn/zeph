//! Icons as Explorer shows them, kept as small picture files once drawn.

use super::shell::{Item, Pixels};
use crate::dirs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Names from icon themes, and what looks like them here.
const ALIKE: &[(&str, &str)] = &[
    ("user-home", "shell:UsersFilesFolder"),
    ("user-desktop", "shell:Desktop"),
    ("folder-documents", "shell:Personal"),
    ("folder-download", "shell:Downloads"),
    ("folder-music", "shell:My Music"),
    ("folder-pictures", "shell:My Pictures"),
    ("folder-videos", "shell:My Video"),
    ("user-trash", "shell:RecycleBinFolder"),
    ("computer", "shell:MyComputerFolder"),
    ("inode-directory", "folder"),
    ("audio-x-generic", ".mp3"),
    ("video-x-generic", ".mp4"),
    ("image-x-generic", ".png"),
    ("text-plain", ".txt"),
    ("application-x-executable", ".exe"),
    ("application-x-addon", ".dll"),
    ("applications-utilities", ".cmd"),
    ("preferences-plugin", ".dll"),
    ("preferences-system", "app:windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel"),
];

/// `app:ID`, `of:PATH`, `.ending`, or a name from an icon theme.
pub fn search(name: &str, size: u32) -> Option<PathBuf> {
    let name = ALIKE.iter().find(|a| a.0 == name).map_or(name, |a| a.1);
    let file = dirs::cache().join("icons").join(format!("{}-{size}", crate::md5::hex(name.as_bytes())));
    // An application may look different after an update.
    let fresh = file.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a < Duration::from_secs(14 * 86400));
    if fresh {
        return Some(file);
    }
    let item = if let Some(id) = name.strip_prefix("app:") {
        Item::named(&format!("shell:AppsFolder\\{id}"))
    } else if let Some(path) = name.strip_prefix("of:") {
        Item::named(path)
    } else if name.starts_with('.') {
        Item::supposed(&format!("C:/file{name}"))
    } else if name == "folder" {
        Item::named(&std::env::var("SystemRoot").map(|r| r + "/System32").unwrap_or_default())
    } else if name == "drive-harddisk" {
        Item::named(&std::env::var("SystemDrive").map(|d| d + "/").unwrap_or_default())
    } else if name.starts_with("shell:") {
        Item::named(name)
    } else {
        None
    };
    let p = item?.picture(size, false)?;
    keep(&file, &p).then_some(file)
}

/// Write pixels as a bitmap file with see-through parts.
pub fn keep(file: &Path, p: &Pixels) -> bool {
    let bytes = p.px.len() * 4;
    let mut d = Vec::with_capacity(122 + bytes);
    d.extend(b"BM");
    for n in [122 + bytes as u32, 0, 122, 108, p.w as u32, (p.h as u32).wrapping_neg(), 1 | 32 << 16, 3, bytes as u32, 0, 0, 0, 0, 0xff0000, 0xff00, 0xff, 0xff00_0000] {
        d.extend(n.to_le_bytes());
    }
    d.resize(122, 0);
    for px in &p.px {
        let a = px >> 24;
        let un = |v: u32| if a == 0 { 0 } else { ((v * 255 + a / 2) / a).min(255) };
        d.extend((a << 24 | un(px >> 16 & 255) << 16 | un(px >> 8 & 255) << 8 | un(px & 255)).to_le_bytes());
    }
    let Some(dir) = file.parent() else { return false };
    let kept = std::fs::create_dir_all(dir).is_ok() && dirs::write(file, &d).is_ok();
    crate::room::tidy(dir, 2000, crate::room::ICONS);
    kept
}
