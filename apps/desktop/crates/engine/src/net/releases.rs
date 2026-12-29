//! The versions of Zeph that were published, and fetching one of them.

use super::{answer, curl, fetch};
use crate::json::Json;
use crate::{dirs, sha256};
use std::path::PathBuf;

/// Another place can be named while building, to try updates without publishing.
const PLACE: &str = match option_env!("ZEPH_RELEASES") {
    Some(place) => place,
    None => "https://api.github.com/repos/hambn/zeph",
};

/// More than any version should ever be.
const MOST: usize = 64_000_000;

/// A version by its parts, to compare.
pub fn numbers(version: &str) -> Vec<u32> {
    version.split('.').filter_map(|n| n.parse().ok()).collect()
}

/// The highest version among the tags of nightly ones.
fn newest_nightly(tags: &str) -> Option<String> {
    let j = Json::read(tags)?;
    let v = j.list().iter().filter_map(|t| t.get("ref").str().strip_prefix("refs/tags/nightly-")).filter(|v| v.split('.').all(|n| n.parse::<u32>().is_ok()));
    v.max_by_key(|v| numbers(v)).map(String::from)
}

/// What this computer needs of a version, as `pack` names it.
pub fn file_name(ending: &str) -> String {
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        a => a,
    };
    format!("Zeph-{}-{arch}.{ending}", if cfg!(windows) { "Windows" } else { "Linux" })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// What is new, a line each.
    pub notes: Vec<String>,
    pub size: u64,
    file: String,
    url: String,
    digest: String,
}

impl Release {
    fn read(text: &str, file: &str) -> Result<Release, String> {
        Release::of(&Json::read(text).ok_or("The answer could not be read")?, file)
    }

    fn of(j: &Json, file: &str) -> Result<Release, String> {
        let tag = j.get("tag_name").str();
        let version = tag.strip_prefix("nightly-").or(tag.strip_prefix('v')).unwrap_or(tag).to_string();
        if version.is_empty() || !version.split('.').all(|n| n.parse::<u32>().is_ok()) {
            return Err("The answer names no version".into());
        }
        let asset = j.get("assets").list().iter().find(|a| a.get("name").str() == file).ok_or_else(|| format!("Zeph {version} has no file for this computer"))?;
        let digest = asset.get("digest").str().strip_prefix("sha256:").filter(|d| d.len() == 64).ok_or_else(|| format!("Zeph {version} cannot be checked, so it is not fetched"))?;
        let notes = j.get("body").str().lines().filter_map(|l| l.trim().strip_prefix("- ").or(l.trim().strip_prefix("* "))).map(|l| l.trim().to_string()).collect();
        Ok(Release { version, notes, size: asset.get("size").num().unwrap_or(0.0) as u64, file: file.into(), url: asset.get("browser_download_url").str().into(), digest: digest.to_lowercase() })
    }

    /// The stable one that was published last, as a file of this kind.
    pub fn latest(ending: &str) -> Result<Release, String> {
        Release::read(&fetch(&format!("{PLACE}/releases/latest"))?, &file_name(ending))
    }

    /// The newest of all, nightly or stable. GitHub lists releases in an order of
    /// its own, so the nightly one is looked up by its tag, which it gets once
    /// all of its files are there.
    pub fn newest(ending: &str) -> Result<Release, String> {
        let stable = Release::latest(ending)?;
        match newest_nightly(&fetch(&format!("{PLACE}/git/matching-refs/tags/nightly-"))?) {
            Some(v) if numbers(&v) > numbers(&stable.version) => Release::read(&fetch(&format!("{PLACE}/releases/tags/nightly-{v}"))?, &file_name(ending)),
            _ => Ok(stable),
        }
    }

    pub fn newer_than(&self, version: &str) -> bool {
        numbers(&self.version) > numbers(version)
    }

    /// Fetch its file, unless that was done before. It is as it was published,
    /// or it is not kept.
    pub fn download(&self) -> Result<PathBuf, String> {
        let dir = folder();
        let file = dir.join(&self.file);
        if std::fs::read(&file).is_ok_and(|d| sha256::hex(&d) == self.digest) {
            return Ok(file);
        }
        let mut c = curl(&self.url);
        // As long as it takes, while something comes.
        c.args(["--max-time", "1800", "--connect-timeout", "12", "--speed-limit", "1000", "--speed-time", "30"]);
        let data = answer(c, &self.url, MOST)?;
        if sha256::hex(&data) != self.digest {
            return Err("What came is not what was published, so it was thrown away".into());
        }
        // The launcher and the window may both be at it.
        let part = dir.join(std::process::id().to_string());
        std::fs::create_dir_all(&dir).and_then(|_| dirs::write(&part, &data)).and_then(|_| std::fs::rename(&part, &file)).map_err(|e| format!("It could not be kept: {e}"))?;
        Ok(file)
    }
}

fn folder() -> PathBuf {
    dirs::cache().join("update")
}

/// Throw away what was fetched, once it is in place.
pub fn clear() {
    let _ = std::fs::remove_dir_all(folder());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, name: &str, digest: &str) -> String {
        format!(r#"{{"tag_name":"{tag}","body":"Words.\r\n\r\n- One thing\r\n* Another\r\n\r\n| a | b |","assets":[{{"name":"LICENSE","size":1}},{{"name":"{name}","size":7,"digest":"{digest}","browser_download_url":"https://example.org/z"}}]}}"#)
    }

    #[test]
    fn reads_a_release() {
        let digest = format!("sha256:{}", "a".repeat(64));
        let r = Release::read(&answer("v0.10.0", "Z", &digest), "Z").unwrap();
        assert_eq!((r.version.as_str(), r.size, r.url.as_str()), ("0.10.0", 7, "https://example.org/z"));
        assert_eq!(r.notes, ["One thing", "Another"]);
        assert!(r.newer_than("0.9.9") && !r.newer_than("0.10.0") && !r.newer_than("1.0.0"));
    }

    #[test]
    fn finds_the_newest_nightly() {
        let list = |tags: &[&str]| format!("[{}]", tags.iter().map(|t| format!(r#"{{"ref":"refs/tags/{t}"}}"#)).collect::<Vec<_>>().join(","));
        assert_eq!(newest_nightly(&list(&["nightly-0.7.3.12", "nightly-0.7.3.9", "nightly-odd"])).unwrap(), "0.7.3.12");
        assert_eq!(newest_nightly("[]"), None);
        // It comes after the stable one it is counted from, and before the next.
        assert!(numbers("0.7.3") < numbers("0.7.3.12") && numbers("0.7.3.12") < numbers("0.7.4"));
        assert_eq!(Release::read(&answer("nightly-0.7.3.12", "Z", &format!("sha256:{}", "a".repeat(64))), "Z").unwrap().version, "0.7.3.12");
    }

    #[test]
    fn takes_only_what_can_be_checked() {
        let digest = format!("sha256:{}", "a".repeat(64));
        assert!(Release::read(&answer("v1.0.0", "Z", ""), "Z").is_err());
        assert!(Release::read(&answer("v1.0.0", "Other", &digest), "Z").is_err());
        assert!(Release::read(&answer("../../x", "Z", &digest), "Z").is_err());
        assert!(Release::read("{}", "Z").is_err() && Release::read("<html>", "Z").is_err());
    }
}
