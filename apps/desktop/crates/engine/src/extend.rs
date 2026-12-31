//! Extensions: a folder with a few lines about a program, and the program. It
//! is started when its keyword and something after it were typed, prints what
//! to list, and ends. Until then it costs nothing, and it never runs before
//! the user turned it on.

use crate::dirs;
use crate::os::script;
/// What the program of a new one is called.
pub use crate::os::script::FILE;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extension {
    /// The name of its folder.
    pub id: String,
    pub name: String,
    pub about: String,
    pub keyword: String,
    /// The program and what it is always told, without a shell in between.
    pub run: Vec<String>,
    /// A name from the icon theme, or a picture in its folder.
    pub icon: String,
    /// Has something to say before anything follows the keyword.
    pub eager: bool,
    pub dir: PathBuf,
}

/// What Enter does with a line.
#[derive(Clone, Debug, PartialEq)]
pub enum Then {
    Nothing,
    Copy(String),
    /// An address or a file.
    Open(String),
    /// Put this in the search field.
    Type(String),
    /// Start the extension again with `do` and this.
    Do(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub title: String,
    pub note: String,
    pub then: Then,
}

const MANIFEST: &str = "extension";
const PATIENCE: Duration = Duration::from_secs(8);

pub fn home() -> PathBuf {
    crate::folders::now(crate::folders::EXTENSIONS)
}

/// Whether there are any in this folder.
pub fn any_in(dir: &Path) -> bool {
    std::fs::read_dir(dir).into_iter().flatten().flatten().any(|d| d.path().join(MANIFEST).is_file())
}

fn read(id: &str, dir: PathBuf, t: &str) -> Option<Extension> {
    let mut e = Extension { id: id.into(), name: id.into(), dir, ..Extension::default() };
    for (k, v) in t.lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| l.split_once('=')) {
        let v = v.trim();
        match k.trim() {
            "name" => e.name = v.into(),
            "about" => e.about = v.into(),
            "keyword" => e.keyword = v.to_lowercase(),
            "run" => e.run = v.split_whitespace().map(String::from).collect(),
            "icon" => e.icon = v.into(),
            "eager" => e.eager = v == "yes",
            _ => {}
        }
    }
    (!e.run.is_empty() && !e.keyword.is_empty() && !e.keyword.contains(char::is_whitespace)).then_some(e)
}

/// Those in the folder, with the ones that cannot be used and why.
pub fn all() -> (Vec<Extension>, Vec<(String, String)>) {
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for d in std::fs::read_dir(home()).into_iter().flatten().flatten() {
        let id = d.file_name().to_string_lossy().into_owned();
        if id.starts_with('.') || !d.path().is_dir() {
            continue;
        }
        match std::fs::read_to_string(d.path().join(MANIFEST)) {
            Ok(t) => match read(&id, d.path(), &t) {
                Some(e) => good.push(e),
                None => bad.push((id, "its “extension” file needs a “keyword” of one word and a “run” line".into())),
            },
            Err(_) => bad.push((id, "it has no readable “extension” file".into())),
        }
    }
    good.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    bad.sort();
    (good, bad)
}

impl Extension {
    /// The icon as a name or a path.
    pub fn picture(&self) -> String {
        let p = self.dir.join(&self.icon);
        if self.icon.contains('.') && p.is_file() { dirs::text(&p) } else { self.icon.clone() }
    }

    fn start(&self, args: &[&str], stop: &dyn Fn() -> bool) -> Result<String, String> {
        let own = self.dir.join(&self.run[0]);
        let program = if own.is_file() { own } else { PathBuf::from(&self.run[0]) };
        let mut line = script::with(&program);
        line.push(dirs::native(&dirs::text(&program)));
        let mut c = Command::new(&line[0]);
        c.args(&line[1..]).args(&self.run[1..]).args(args).current_dir(&self.dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = sys::own_group(&mut c).spawn().map_err(|e| match e.kind() {
            io::ErrorKind::PermissionDenied => format!("{} may not be run: it is not marked as a program", self.run[0]),
            io::ErrorKind::NotFound => format!("{} was not found", self.run[0]),
            _ => format!("{} did not start: {e}", self.run[0]),
        })?;
        let out = child.stdout.take().unwrap();
        let (read, begun) = (AtomicBool::new(false), Instant::now());
        let (text, late, status) = std::thread::scope(|s| {
            let done = &read;
            let reader = s.spawn(move || {
                let mut v = Vec::new();
                let _ = out.take(256 << 10).read_to_end(&mut v);
                done.store(true, Ordering::Release);
                v
            });
            let mut late = false;
            while !read.load(Ordering::Acquire) {
                late = begun.elapsed() > PATIENCE;
                if late || stop() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(4));
            }
            // With everything it started, so that nothing is left behind.
            let status = child.try_wait().ok().flatten().or_else(|| {
                let end = Instant::now() + Duration::from_millis(if late { 0 } else { 100 });
                while !stop() && Instant::now() < end {
                    if let Ok(Some(s)) = child.try_wait() {
                        return Some(s);
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                sys::end_group(child.id());
                let _ = child.kill();
                child.wait().ok()
            });
            (reader.join().unwrap_or_default(), late, status)
        });
        if late {
            return Err(format!("{} took too long", self.name));
        }
        if text.is_empty() && status.is_some_and(|s| s.code().is_some_and(|c| c != 0)) {
            return Err(format!("{} ended with an error", self.name));
        }
        Ok(String::from_utf8_lossy(&text).into_owned())
    }

    /// What it lists for this text.
    pub fn ask(&self, text: &str, stop: &dyn Fn() -> bool) -> Result<Vec<Line>, String> {
        Ok(self.start(&[text], stop)?.lines().filter(|l| !l.trim().is_empty()).take(200).map(line).collect())
    }

    /// Do what one of its lines asks for; what it prints is said to the user.
    pub fn act(&self, what: &str) -> Result<String, String> {
        Ok(self.start(&["do", what], &|| false)?.lines().next().unwrap_or("").trim().to_string())
    }
}

/// "title⇥note⇥copy:text"
fn line(l: &str) -> Line {
    let mut p = l.splitn(3, '\t');
    let title = p.next().unwrap_or("").trim().to_string();
    let note = p.next().unwrap_or("").trim().to_string();
    let then = match p.next().and_then(|a| a.trim_end().split_once(':')) {
        Some(("copy", v)) => Then::Copy(v.into()),
        Some(("open", v)) => Then::Open(v.trim().into()),
        Some(("type", v)) => Then::Type(v.into()),
        Some(("do", v)) => Then::Do(v.into()),
        Some(_) => Then::Nothing,
        None => Then::Copy(title.clone()),
    };
    Line { title, note, then }
}

fn folder_name(name: &str) -> String {
    let s: String = name.trim().to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    s.split('-').filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-")
}

fn free(name: &str) -> PathBuf {
    let stem = Some(folder_name(name)).filter(|n| !n.is_empty()).unwrap_or_else(|| "my-extension".into());
    (1..).map(|i| home().join(if i == 1 { stem.clone() } else { format!("{stem}-{i}") })).find(|p| !p.exists()).unwrap()
}

/// A small one that works, to change into something else.
pub fn create(name: &str) -> io::Result<PathBuf> {
    let dir = free(name);
    std::fs::create_dir_all(&dir)?;
    let id = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    std::fs::write(dir.join(MANIFEST), format!("# Turn it on in Zeph Settings, then type “{id} something”.\nname = {}\nabout = Says what you typed in other ways\nkeyword = {id}\nrun = ./{}\n# A name from your icon theme, or a picture in this folder.\nicon = applications-utilities\n# With “yes” it is also asked while nothing follows the keyword.\neager = no\n", if name.trim().is_empty() { "My extension" } else { name.trim() }, script::FILE))?;
    let run = dir.join(script::FILE);
    std::fs::write(&run, script::TEXT)?;
    script::allow(&run)?;
    Ok(dir)
}

/// Fetch one with git. It stays off until it is turned on.
pub fn add(address: &str) -> Result<PathBuf, String> {
    let address = address.trim();
    if !address.starts_with("https://") || address.contains(char::is_whitespace) {
        return Err("The address of a git repository begins with https://".into());
    }
    let name = address.trim_end_matches('/').trim_end_matches(".git").rsplit('/').next().unwrap_or("");
    let dir = free(name);
    std::fs::create_dir_all(home()).map_err(|e| e.to_string())?;
    let mut git = Command::new("git");
    git.args(["-c", "protocol.allow=never", "-c", "protocol.https.allow=always", "-c", "core.hooksPath=/dev/null", "clone", "--quiet", "--depth", "1", "--", address])
        .arg(&dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match sys::windowless(&mut git).status() {
        Err(_) => Err("git is not installed".into()),
        Ok(s) if !s.success() => Err("It could not be fetched from there".into()),
        _ if !Path::new(&dir).join(MANIFEST).is_file() => {
            let _ = std::fs::remove_dir_all(&dir);
            Err("That is not an extension: it has no “extension” file".into())
        }
        _ => Ok(dir),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runs_and_reads() {
        assert_eq!(folder_name(" My  Weather! "), "my-weather");
        assert_eq!(line("a\tb\topen:https://x.y/z:1").then, Then::Open("https://x.y/z:1".into()));
        assert_eq!(line("only").then, Then::Copy("only".into()));
        let dir = std::env::temp_dir().join(format!("zeph-ext-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(script::FILE), script::TEXT).unwrap();
        script::allow(&dir.join(script::FILE)).unwrap();
        let e = read("x", dir.clone(), &format!("name = X\nkeyword = X\nrun = ./{}\n", script::FILE)).unwrap();
        let v = e.ask("two words", &|| false).unwrap();
        assert_eq!((v.len(), v[0].title.as_str(), &v[2].then), (3, "TWO WORDS", &Then::Do("two words".into())));
        assert_eq!(e.act("it").unwrap(), "Done: it");
        let slow = read("x", dir.clone(), if cfg!(windows) { "keyword = x\nrun = powershell -NoProfile -Command Start-Sleep\n" } else { "keyword = x\nrun = sleep 30\n" }).unwrap();
        let t = Instant::now();
        // “sleep” is told the text after its own argument, so give it a number.
        let _ = slow.ask("30", &|| t.elapsed() > Duration::from_millis(50));
        assert!(t.elapsed() < Duration::from_secs(2));
        assert!(read("x", dir.clone(), "name = nothing").is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
