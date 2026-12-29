//! Web search in the default browser, and addresses.

use std::sync::OnceLock;

/// What a site gives back for some words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Finds {
    /// Pages from anywhere. With what goes after its address to ask only for
    /// new ones, before the letter of a day, week, month or year.
    Pages(Option<&'static str>),
    /// Pages of its own.
    Its,
    /// An answer or a map: nothing to list.
    Answer,
}

pub struct Engine {
    pub name: &'static str,
    /// The words that stand for it, the one shown first.
    pub keys: &'static [&'static str],
    pub url: &'static str,
    pub color: u32,
    pub finds: Finds,
}

macro_rules! engines {
    ($($name:literal $color:literal [$($k:literal),+] $finds:expr, $url:literal)+) => {
        &[$(Engine { name: $name, keys: &[$($k),+], url: $url, color: $color, finds: $finds }),+]
    };
}
use Finds::{Answer, Its, Pages};
#[rustfmt::skip]
pub const ENGINES: &[Engine] = engines! {
    "Google" 0x4285f4 ["gg", "google"] Pages(Some("&tbs=qdr:")), "https://www.google.com/search?q=%s"
    "DuckDuckGo" 0xde5833 ["dd", "ddg", "duckduckgo"] Pages(Some("&df=")), "https://duckduckgo.com/?q=%s"
    "Brave" 0xfb542b ["brave"] Pages(Some("&tf=p")), "https://search.brave.com/search?q=%s"
    "Startpage" 0x6573ff ["sp", "startpage"] Pages(Some("&with_date=")), "https://www.startpage.com/do/search?query=%s"
    "Bing" 0x0c8484 ["bing"] Pages(None), "https://www.bing.com/search?q=%s"
    "YouTube" 0xff0033 ["yt", "youtube"] Its, "https://www.youtube.com/results?search_query=%s"
    "GitHub" 0x8b949e ["gh", "github"] Its, "https://github.com/search?q=%s"
    "Wikipedia" 0xa7a9ac ["wiki", "wp", "wikipedia"] Its, "https://en.wikipedia.org/w/index.php?search=%s"
    "Google Maps" 0x34a853 ["map", "maps"] Answer, "https://www.google.com/maps/search/%s"
    "Google Translate" 0x4285f4 ["tr", "gt"] Answer, "https://translate.google.com/?sl=auto&op=translate&text=%s"
    "Reddit" 0xff4500 ["rd", "reddit"] Its, "https://www.reddit.com/search/?q=%s"
    "Arch Wiki" 0x1793d1 ["aw", "arch"] Its, "https://wiki.archlinux.org/index.php?search=%s"
    "AUR" 0x1793d1 ["aur"] Its, "https://aur.archlinux.org/packages?K=%s"
    "ChatGPT" 0x10a37f ["gpt", "chatgpt"] Answer, "https://chatgpt.com/?q=%s"
    "Claude" 0xd97757 ["cl", "claude"] Answer, "https://claude.ai/new?q=%s"
};

pub fn encode(s: &str) -> String {
    escape(s, b"-_.~")
}

pub fn encode_path(s: &str) -> String {
    escape(s, b"-_.~/!$&'()*+,;=:@")
}

fn escape(s: &str, keep: &[u8]) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || keep.contains(&b) { out.push(b as char) } else { out += &format!("%{b:02X}") }
    }
    out
}

pub fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match s.get(i + 1..i + 3).filter(|_| b[i] == b'%').and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Engine {
    pub fn address(&self, q: &str) -> String {
        with(self.url, q)
    }

    /// Whether it looks everywhere, not only at home.
    pub fn everywhere(&self) -> bool {
        matches!(self.finds, Pages(_))
    }

    /// What to add to its address for pages of the last so many days.
    pub fn since(&self, days: u32) -> Option<String> {
        let Pages(Some(ask)) = self.finds else { return None };
        let long = match days {
            0..=1 => "d",
            2..=7 => "w",
            8..=31 => "m",
            _ => "y",
        };
        Some(format!("{ask}{long}"))
    }
}

/// An address with these words in the place of its `%s`.
pub fn with(url: &str, q: &str) -> String {
    if q.trim().is_empty() && url.contains("%s") {
        // Without words, the site itself.
        let from = url.find("://").map_or(0, |i| i + 3);
        let end = url[from..].find('/').map_or(url.len(), |i| i + from);
        return url[..end].to_string();
    }
    url.replace("%s", &encode(q.trim()))
}

/// "yt cats" or "yt:cats": which engine, and the words. The flag says the colon was used, which leaves no doubt.
pub fn prefixed(text: &str) -> Option<(usize, &str, bool)> {
    let t = text.trim_start();
    let i = t.find([' ', ':'])?;
    let key = t[..i].to_lowercase();
    let e = ENGINES.iter().position(|e| e.keys.contains(&key.as_str()))?;
    Some((e, t[i + 1..].trim_start(), t.as_bytes()[i] == b':'))
}

/// A site someone else set up to be searched by a short word.
#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub name: String,
    pub keys: Vec<String>,
    /// With `%s` where the words go.
    pub url: String,
}

/// Whether an address may end so. Every country has an ending, but those that
/// files have too are left to them: "notes.md" is no address in Moldova.
fn is_top(site: &str, end: &str) -> bool {
    const TOPS: &str = "com org net io dev app ai co me tv gg xyz info edu gov uk de fr it es nl eu ir us ca au jp in br ch at se no fi pl be dk cz pt ru tr";
    static MORE: OnceLock<Vec<String>> = OnceLock::new();
    let more = || {
        let codes = crate::os::zones::countries().iter().map(|c| c.0.to_lowercase());
        // Terraform's files, which the list of types doesn't have.
        codes.filter(|c| c != "tf" && crate::mime::of_ending(c) == crate::mime::UNKNOWN).collect()
    };
    TOPS.split(' ').any(|t| t == end) || (end.len() == 2 && site.contains(|c: char| c.is_ascii_alphabetic()) && MORE.get_or_init(more).iter().any(|c| c == end))
}

/// Text that is an address, ready to open.
pub fn address(text: &str) -> Option<String> {
    let t = text.trim();
    if t.contains(char::is_whitespace) || t.len() < 4 {
        return None;
    }
    let low = t.to_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") {
        return (t.len() > 9).then(|| t.to_string());
    }
    let host = low.split(['/', '?', '#']).next()?;
    let (name, port) = host.split_once(':').map_or((host, None), |(a, b)| (a, Some(b)));
    if port.is_some_and(|p| p.parse::<u16>().is_err()) {
        return None;
    }
    if name == "localhost" && port.is_some() {
        return Some(format!("http://{t}"));
    }
    let (site, end) = name.rsplit_once('.')?;
    let ok = !site.is_empty() && name.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    (ok && is_top(site, end)).then(|| format!("https://{t}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        assert_eq!(address("github.com/a b"), None);
        assert_eq!(address("github.com/rust").as_deref(), Some("https://github.com/rust"));
        assert_eq!(address("localhost:3000").as_deref(), Some("http://localhost:3000"));
        assert_eq!(address("3.14"), None);
        for file in ["notes.txt", "notes.md", "main.rs", "main.tf", "run.sh", "3.mm"] {
            assert_eq!(address(file), None, "{file}");
        }
        assert_eq!(address("example.co.za").as_deref(), Some("https://example.co.za"));
        let (e, q, c) = prefixed("yt cats & dogs").unwrap();
        let e = &ENGINES[e];
        assert_eq!((e.name, q, c), ("YouTube", "cats & dogs", false));
        assert_eq!((e.since(3), ENGINES[0].since(3).as_deref()), (None, Some("&tbs=qdr:w")));
        assert!(e.address(q).ends_with("cats%20%26%20dogs"));
        assert_eq!(decode("a%20b%zz"), "a b%zz");
    }
}
