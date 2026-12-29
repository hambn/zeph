//! The few things that need the internet. Each runs only when asked for by
//! name, over https, through the system's own curl.

mod languages;
pub(crate) mod markup;
mod rates;
pub mod releases;
mod translate;
pub use languages::{LANGUAGES, guess, language, language_name};
pub use markup::plain;
use markup::unescape;
pub use rates::Rates;
pub use translate::{Translation, translate};

use crate::dirs;
use std::process::{Command, Stdio};

pub(crate) fn fetch(url: &str) -> Result<String, String> {
    bytes(url, 4_000_000).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Whether nobody on the way can read what is sent there: over https, or to
/// a server on this machine.
fn encrypted(url: &str) -> bool {
    url.starts_with("https://") || ["http://localhost", "http://127.0.0.1", "http://[::1]"].iter().any(|h| url.strip_prefix(h).is_some_and(|r| r.is_empty() || r.starts_with([':', '/'])))
}

fn curl(url: &str) -> Command {
    let mut c = Command::new("curl");
    // -q: no settings from the user's curlrc, which could write headers into the answer.
    c.args(["-q", "-sS", "-L", "--compressed", "--max-redirs", "8", "--max-time", "12", "-A", "launcher/1.0"]);
    let how = if url.starts_with("http://") && encrypted(url) { "=http" } else { "=https" };
    c.args(["--proto", how, "--proto-redir", how]).stdin(Stdio::null());
    sys::windowless(&mut c);
    c
}

fn failed(code: Option<i32>) -> String {
    match code {
        Some(6 | 7) => "No connection to the internet",
        Some(28) => "The service took too long to answer",
        _ => "The service could not be reached",
    }
    .into()
}

const NONE: &str = "curl is not installed";

/// What is at an address, if it is no larger than `most`.
fn bytes(url: &str, most: usize) -> Result<Vec<u8>, String> {
    answer(curl(url), url, most)
}

fn answer(mut c: Command, url: &str, most: usize) -> Result<Vec<u8>, String> {
    let out = c.args(["--max-filesize", &most.to_string(), "-w", "\n%{http_code}", "--url", url]).output().map_err(|_| NONE)?;
    if !out.status.success() {
        return Err(failed(out.status.code()));
    }
    // The code is on a line of its own, after whatever came.
    let mut body = out.stdout;
    let end = body.iter().rposition(|b| *b == b'\n').unwrap_or(0);
    let code = String::from_utf8_lossy(&body[end..]).trim().to_string();
    body.truncate(end);
    match code.as_str() {
        "200" => Ok(body),
        "404" => Err("Nothing found".into()),
        "429" => Err("Too many requests, try again in a while".into()),
        c => Err(format!("The service answered with an error ({c})")),
    }
}

/// The beginning of what is at an address, however long it goes on.
pub(crate) fn some(url: &str, most: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut p = curl(url).args(["-f", "-H", "Accept: text/html", "--max-time", "5", "--url", url]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| NONE)?;
    let mut b = Vec::new();
    let _ = p.stdout.take().map(|o| o.take(most as u64).read_to_end(&mut b));
    let cut = b.len() >= most;
    if cut {
        let _ = p.kill();
    }
    let s = p.wait().map_err(|e| e.to_string())?;
    // A site that stalls may still have sent what matters.
    let late = s.code() == Some(28) && b.len() > 4000;
    if cut || late || s.success() { Ok(b) } else if s.code() == Some(22) { Err("The site does not let this page be read".into()) } else { Err(failed(s.code())) }
}

/// Text from the internet that does not change much: kept once fetched.
pub(crate) fn kept(url: &str, ask: bool) -> Result<String, String> {
    let dir = dirs::cache().join("words");
    let file = dir.join(crate::md5::hex(url.as_bytes()));
    match std::fs::read_to_string(&file) {
        Ok(t) => Ok(t),
        Err(_) if !ask => Err("Nothing found".into()),
        Err(_) => {
            let t = fetch(url)?;
            if std::fs::create_dir_all(&dir).and_then(|_| dirs::write(&file, t.as_bytes())).is_ok() {
                tidy(&dir, 800);
            }
            Ok(t)
        }
    }
}

/// A picture from the internet, kept so that it is fetched only once.
pub fn picture(url: &str) -> Option<std::path::PathBuf> {
    let dir = dirs::cache().join("pictures");
    let file = dir.join(crate::md5::hex(url.as_bytes()));
    if !file.is_file() {
        let data = bytes(url, 8_000_000).ok()?;
        std::fs::create_dir_all(&dir).ok()?;
        dirs::write(&file, &data).ok()?;
        tidy(&dir, 60);
    }
    Some(file)
}

/// Keep a picture that came from somewhere else, such as a player.
pub fn keep_picture(data: &[u8]) -> Option<std::path::PathBuf> {
    let dir = dirs::cache().join("pictures");
    let file = dir.join(crate::md5::hex(data));
    if !file.is_file() {
        std::fs::create_dir_all(&dir).ok()?;
        dirs::write(&file, data).ok()?;
        tidy(&dir, 60);
    }
    Some(file)
}

/// Leave only the newest files in a folder.
pub(crate) fn tidy(dir: &std::path::Path, keep: usize) {
    let mut v: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, p) in v.into_iter().skip(keep) {
        let _ = std::fs::remove_file(p);
    }
}
