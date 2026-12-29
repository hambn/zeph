//! Linux inside Windows. Nothing here ever starts one: that takes gigabytes of
//! memory, which nobody asked for by typing a word.

use crate::files::guest::{self, script};
use std::io::{BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;
use sys::windows::registry::{Root, keys, string};

const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Lxss";
/// All files of one are listed again after so long, the user's own ones there
/// with every look.
const DAY: Duration = Duration::from_secs(86400);
/// Longer than any takes that is well.
const LONG: Duration = Duration::from_secs(90);

/// Those that are installed, without the ones programs made for themselves.
fn installed() -> Vec<String> {
    let name = |k: String| string(Root::User, &format!("{KEY}\\{k}"), "DistributionName");
    keys(Root::User, KEY).into_iter().filter_map(name).filter(|n| !n.starts_with("docker-desktop") && !n.starts_with("rancher-desktop") && !n.starts_with("podman-")).collect()
}

/// Whether a file is in one of them.
pub fn has(path: &str) -> bool {
    ["//wsl$/", "//wsl.localhost/"].iter().any(|t| path.get(..t.len()).is_some_and(|p| p.eq_ignore_ascii_case(t)))
}

/// Run `wsl.exe`, give it something to read and hand on what it says. It is
/// ended when it hangs, which it is known for.
fn run<T>(args: &[&str], input: &str, read: impl FnOnce(BufReader<std::process::ChildStdout>) -> T) -> Option<T> {
    let mut child = sys::windowless(Command::new("wsl.exe").args(args)).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let (mut to, from) = (child.stdin.take()?, child.stdout.take()?);
    let (done, wait) = channel::<()>();
    let end = std::thread::spawn(move || {
        if wait.recv_timeout(LONG) == Err(RecvTimeoutError::Timeout) {
            let _ = child.kill();
        }
        child.wait().is_ok_and(|s| s.success())
    });
    let _ = to.write_all(input.as_bytes());
    drop(to);
    let out = read(BufReader::with_capacity(1 << 16, from));
    drop(done);
    // `find` complains about folders it may not enter, which is no failure.
    let _ = end.join();
    Some(out)
}

fn list_name(distro: &str) -> String {
    format!("wsl-{}", distro.replace(|c: char| !(c.is_alphanumeric() || "._-".contains(c)), "_"))
}

/// List the files of those that run. Whether there was one.
pub fn list(base: &Path, all: bool) -> bool {
    let there = installed();
    // Those that were removed are no longer searched.
    for which in ["own", "rest"] {
        for l in guest::lists(base, which) {
            if !there.iter().any(|d| l == format!("{}-{which}", list_name(d))) {
                let _ = std::fs::remove_file(base.join(format!("{l}.list")));
            }
        }
    }
    if there.is_empty() {
        return false;
    }
    let running = run(&["--list", "--running", "--quiet"], "", |mut r| {
        let mut b = Vec::new();
        let _ = std::io::Read::read_to_end(&mut r, &mut b);
        guest::words(&b)
    })
    .unwrap_or_default();
    let mut any = false;
    for d in there.iter().filter(|d| running.contains(d)) {
        let name = list_name(d);
        let made = std::fs::metadata(base.join(format!("{name}-rest.list"))).and_then(|m| m.modified()).ok();
        let all = all || made.and_then(|m| m.elapsed().ok()).is_none_or(|t| t > DAY);
        let got = run(&["--distribution", d, "--exec", "sh"], &script(all), |r| guest::read(r, &format!("//wsl$/{d}"), base, &name, all));
        any |= matches!(got, Some(Ok(1..)));
    }
    any
}

#[cfg(test)]
mod tests {
    use crate::files::Item;

    #[test]
    fn what_is_in_one_is_believed_unseen() {
        let at = |p: &str| Item::at(p).map(|i| (i.name, i.dir));
        assert_eq!(at("//wsl$/none/home/ada/a.txt"), Some(("a.txt".into(), false)));
        assert_eq!(at("//wsl$/none/home/ada/.config"), Some((".config".into(), true)));
        assert_eq!(at("C:/there/is/nothing.txt"), None);
    }
}
