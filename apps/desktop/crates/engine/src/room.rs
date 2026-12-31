//! How much Zeph may keep on the drive: 100 MB with everything, however full
//! a computer is. Whoever writes something down asks here how much of that is
//! theirs. What doesn't fit is left out, the least useful first.
//!
//! A list is written anew beside the old one, so the largest counts twice.

use std::path::{Path, PathBuf};

const MB: u64 = 1 << 20;

/// The names of every file, in all lists together.
const LISTS: u64 = 21 * MB;
/// Of these, the user's own.
const OWN: u64 = 12 * MB;
/// Each list of a Linux inside Windows.
const GUEST: u64 = 2 * MB;
/// There is always so much for a list.
const LEAST: u64 = MB;
/// What files say about themselves.
const DETAILS: u64 = 5 * MB;
/// The text in pictures.
const SEEN: u64 = 5 * MB;
/// Words taken out of documents.
pub const TEXTS: u64 = 6 * MB;
/// Everything that was copied, and one picture of it.
pub const CLIPS: u64 = 12 * MB;
pub const CLIP: usize = 11 << 20;
/// Pictures and words from the internet.
pub const PICTURES: u64 = 4 * MB;
pub const WORDS: u64 = 2 * MB;
/// Icons, and looks at files, as Windows draws them.
pub const ICONS: u64 = 4 * MB;
pub const LOOKS: u64 = 6 * MB;

/// How long the list with this name may get.
pub fn list(base: &Path, name: &str) -> u64 {
    if let Some(of) = name.strip_suffix("-more") {
        return list(base, of).saturating_sub(size(&base.join(format!("{of}.list"))));
    }
    match name {
        "own" => OWN,
        "details" => DETAILS,
        "seen" => SEEN,
        "rest" => {
            let others = files(base).into_iter().filter(|(p, _)| p.extension().is_some_and(|e| e == "list") && !["rest", "details", "seen"].iter().any(|n| p.file_stem().is_some_and(|s| s == *n)));
            LISTS.saturating_sub(others.map(|f| f.1).sum()).max(LEAST)
        }
        _ => GUEST,
    }
}

fn size(p: &Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

/// The files in a folder with their lengths.
fn files(dir: &Path) -> Vec<(PathBuf, u64)> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| Some((e.path(), e.metadata().ok().filter(|m| m.is_file())?.len()))).collect()
}

/// Leave only the newest files in a folder: so many, and so much of them.
pub fn tidy(dir: &Path, count: usize, most: u64) {
    let when = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut v: Vec<_> = files(dir).into_iter().map(|(p, n)| (when(&p), p, n)).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    let mut all = 0;
    for (i, (_, p, n)) in v.into_iter().enumerate() {
        all += n;
        // The one that was just written is there to be used.
        if i > 0 && (i >= count || all > most) {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_fits() {
        // What changed since, and the program itself with a newer one that was
        // just fetched. No system has all of the rest.
        let (news, program) = (3 * MB, 11 * MB);
        let windows = if cfg!(windows) { ICONS + LOOKS } else { 0 };
        assert!(2 * LISTS + DETAILS + SEEN + news + TEXTS + CLIPS + PICTURES + WORDS + windows + program <= 101 * MB);
    }

    #[test]
    fn only_the_newest_stay() {
        let dir = std::env::temp_dir().join(format!("zeph-room-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..6u64 {
            let f = std::fs::File::create(dir.join(i.to_string())).unwrap();
            f.set_len(10).unwrap();
            f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(i * 60)).unwrap();
        }
        let left = || files(&dir).len();
        tidy(&dir, 5, 1000);
        assert_eq!(left(), 5);
        tidy(&dir, 5, 30);
        assert_eq!(left(), 3);
        tidy(&dir, 5, 1);
        assert!(left() == 1 && dir.join("0").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
