//! Where things live, by the XDG rules.

use std::fs::File;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

fn var(name: &str, home: &str) -> PathBuf {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| self::home().join(home))
}

pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| "/".into())
}

pub fn data_home() -> PathBuf {
    var("XDG_DATA_HOME", ".local/share")
}

/// Where every program keeps what it can make again.
pub fn caches() -> PathBuf {
    var("XDG_CACHE_HOME", ".cache")
}

/// Where our state and what can be made again were in versions up to 0.7.8.
pub fn before() -> [PathBuf; 2] {
    [var("XDG_STATE_HOME", ".local/state").join("zeph"), caches().join("zeph")]
}

pub fn config() -> PathBuf {
    var("XDG_CONFIG_HOME", ".config")
}

/// The folder with everything we keep.
pub fn chosen() -> PathBuf {
    config().join("zeph")
}

/// Where the settings were in versions up to 0.7.8.
pub fn chosen_before() -> PathBuf {
    chosen()
}

/// Make a folder that only the user can look into.
pub fn private(p: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(p)
}

/// A new file that only the user can read.
pub fn private_file(p: &Path) -> std::io::Result<File> {
    std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(p)
}

/// A path as text.
pub fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// A path as this system writes it.
pub fn native(p: &str) -> String {
    p.into()
}

/// The opposite: a path as it is written here.
pub fn ours(p: &str) -> String {
    p.into()
}

/// Every place that holds shared data, the user's own first.
pub fn data() -> Vec<PathBuf> {
    let mut v = vec![data_home(), home().join(".local/share/flatpak/exports/share")];
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    // An AppImage puts its own mount in this list for the programs it starts.
    v.extend(sys.split(':').filter(|d| !d.is_empty() && !d.starts_with("/tmp/")).map(PathBuf::from));
    v.extend(["/var/lib/flatpak/exports/share", "/usr/local/share", "/usr/share"].map(PathBuf::from));
    let mut seen = Vec::new();
    v.retain(|p| {
        let p: PathBuf = p.components().collect();
        let new = !seen.contains(&p);
        seen.push(p);
        new
    });
    v
}
