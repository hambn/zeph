//! The web shortcuts Plasma comes with.

use engine::dirs;
use host::system::Site;

/// The sites of its web shortcuts. The user's own come before the same ones of
/// the system.
pub fn sites() -> Vec<Site> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for d in dirs::data() {
        for e in std::fs::read_dir(d.join("kf6/searchproviders")).into_iter().flatten().flatten() {
            if !seen.contains(&e.file_name()) {
                seen.push(e.file_name());
                out.extend(std::fs::read_to_string(e.path()).ok().and_then(|t| site(&t)));
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Only those that take the words as they are, which nearly all do.
pub(super) fn site(text: &str) -> Option<Site> {
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).unwrap_or("").trim();
    let url = get("Query").replace("\\\\", "\\").replacen("\\{@}", "%s", 1);
    let plain = matches!(get("Charset").to_lowercase().as_str(), "" | "utf8" | "utf-8");
    let keys: Vec<String> = get("Keys").split(',').map(|k| k.trim().to_lowercase()).filter(|k| !k.is_empty()).collect();
    let fits = plain && get("Hidden") != "true" && url.contains("%s") && !url.contains("\\{") && !keys.is_empty();
    fits.then(|| Site { name: get("Name").into(), keys, url })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_shortcuts() {
        let of = |query: &str, more: &str| site(&format!("[Desktop Entry]\nName=Films\nName[de]=Filme\nKeys=imdb,Film\nQuery={query}\n{more}"));
        let s = of(r"https://a.example/find?q=\\{@}&x=1", "").unwrap();
        assert_eq!((s.name.as_str(), s.keys.join(" ").as_str(), s.url.as_str()), ("Films", "imdb film", "https://a.example/find?q=%s&x=1"));
        assert_eq!(of(r"https://a.example/\\{1}/\\{2}", ""), None);
        assert_eq!(of(r"https://a.example/\\{@}", "Hidden=true"), None);
        assert_eq!(of(r"https://a.example/\\{@}", "Charset=cp 1251"), None);
    }
}
