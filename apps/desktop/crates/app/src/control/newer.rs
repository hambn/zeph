//! What is known of newer versions, and the way to one from the source: where
//! that came from is asked with git, and it is built here.

use std::path::Path;
use std::process::{Command, Stdio};

pub enum News<T> {
    Unasked,
    Busy(&'static str),
    Same,
    Newer(T),
    Failed(String),
    Done,
}

/// What was changed, newest first, and how many in all.
pub struct Commits(pub Vec<String>, pub usize);

fn git(src: &Path, args: &[&str]) -> Result<String, String> {
    let o = Command::new("git").arg("-C").arg(src).args(args).env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null()).output().map_err(|_| "git is not installed".to_string())?;
    if o.status.success() {
        return Ok(String::from_utf8_lossy(&o.stdout).trim().to_string());
    }
    Err(last_line(&o.stderr))
}

fn last_line(b: &[u8]) -> String {
    let t = String::from_utf8_lossy(b);
    let l = t.lines().rev().find(|l| l.starts_with("error") || l.starts_with("fatal")).or(t.lines().last()).unwrap_or("It gave no reason");
    l.trim_start_matches("fatal: ").trim_start_matches("error: ").to_string()
}

/// Commits that touch this folder; the repository holds other things too.
pub(super) fn look_for_news(src: &Path) -> News<Commits> {
    let r = (|| {
        git(src, &["fetch", "--quiet"])?;
        let n: usize = git(src, &["rev-list", "--count", "HEAD..@{upstream}", "--", "."])?.parse().unwrap_or(0);
        Ok((n, git(src, &["log", "--format=%s", "-8", "HEAD..@{upstream}", "--", "."])?))
    })();
    match r {
        Ok((0, _)) => News::Same,
        Ok((n, t)) => News::Newer(Commits(t.lines().map(String::from).collect(), n)),
        Err(e) => News::Failed(e),
    }
}

/// Fetch, build and install. What was there keeps working until the end.
pub(super) fn renew(src: &Path) -> Result<(), String> {
    git(src, &["merge", "--ff-only", "--quiet", "@{upstream}"])?;
    let o = Command::new("sh").arg("pack").current_dir(src).stdin(Stdio::null()).output().map_err(|e| format!("It could not be built: {e}"))?;
    if !o.status.success() {
        return Err(last_line(&o.stderr));
    }
    if sys::quietly(Command::new(src.join("dist").join(engine::net::releases::file_name("AppImage"))).arg("setup")) { Ok(()) } else { Err("The new version was built, but could not be installed".into()) }
}
