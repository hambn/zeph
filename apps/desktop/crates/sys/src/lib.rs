//! What the standard library lacks: a few operating-system calls, the
//! compression that files everywhere use, and a quick search in text.

pub mod guard;
pub mod inflate;
pub mod pack;
pub mod seek;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
pub mod windows;

#[cfg(unix)]
pub use unix::*;
#[cfg(windows)]
pub use windows::shared::*;

use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

/// Run a program to its end, with nothing to read and nothing shown. Whether it went well.
pub fn quietly(cmd: &mut Command) -> bool {
    windowless(cmd).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

static CHILDREN: Mutex<Vec<Child>> = Mutex::new(Vec::new());

fn remember_child(child: Child) {
    collect_children();
    CHILDREN.lock().unwrap().push(child);
}

/// Clear away programs started here that have ended.
pub fn collect_children() {
    CHILDREN.lock().unwrap().retain_mut(|c| matches!(c.try_wait(), Ok(None)));
}

#[cfg(test)]
mod tests {
    use super::Map;

    /// A search may read the list of files at the moment it is made anew.
    #[test]
    fn a_file_is_replaced_while_it_is_read() {
        let dir = std::env::temp_dir().join(format!("zeph-map-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (now, new) = (dir.join("now"), dir.join("new"));
        std::fs::write(&now, "old").unwrap();
        std::fs::write(&new, "newer").unwrap();
        let map = Map::file(&now).unwrap();
        std::fs::rename(&new, &now).unwrap();
        assert_eq!((&map[..], &*std::fs::read(&now).unwrap()), (&b"old"[..], &b"newer"[..]));
        drop(map);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
