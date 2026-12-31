//! Where things live. Paths are written with `/` between their parts here,
//! whatever the system does.

pub use crate::os::dirs::*;

/// What we keep: history, what was learned, and how things stand.
pub fn state() -> std::path::PathBuf {
    crate::folders::made(crate::folders::DATA)
}

/// The part of it that can be made again.
pub fn cache() -> std::path::PathBuf {
    let p = state().join("cache");
    let _ = private(&p);
    p
}

/// Write a file so that a crash halfway cannot leave a broken one. A link
/// stays one: what it leads to is written.
pub fn write(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let real = path.is_symlink().then(|| path.canonicalize().ok()).flatten();
    let path = real.as_deref().unwrap_or(path);
    let tmp = path.with_extension("new");
    let mut f = private_file(&tmp)?;
    f.write_all(data)?;
    std::fs::rename(tmp, path)
}

/// A path as people write it.
pub fn long(p: &str) -> String {
    let p = ours(p);
    match p.strip_prefix('~') {
        Some(rest) => format!("{}{rest}", home().display()),
        None => p,
    }
    .trim_end_matches('/')
    .into()
}

/// A path as it is shown.
pub fn short(p: &str) -> String {
    let h = home();
    match p.strip_prefix(h.to_str().unwrap_or("/")) {
        Some("") => "Home".into(),
        Some(r) if r.starts_with('/') => native(&format!("~{r}")),
        _ if p == "/" => if cfg!(windows) { "This PC".into() } else { p.into() },
        _ if p.starts_with("shell:") => "Recycle Bin".into(),
        _ => native(p),
    }
}

/// The last part of a path: its name.
pub fn name(p: &str) -> &str {
    p.trim_end_matches('/').rsplit('/').next().unwrap_or("")
}

/// The folder something is in. A drive is in "/", the top of everything.
pub fn above(p: &str) -> String {
    match p.trim_end_matches('/').rsplit_once('/') {
        Some((up, _)) if !up.is_empty() => up.into(),
        _ => "/".into(),
    }
}
