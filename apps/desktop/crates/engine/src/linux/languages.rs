//! The names of languages, from the iso-codes package.

use crate::dirs;
use crate::json::Json;

/// Every language that has a code of two letters: its name and that code.
pub fn all() -> Vec<(String, String)> {
    let text = dirs::data().iter().find_map(|d| std::fs::read_to_string(d.join("iso-codes/json/iso_639-2.json")).ok());
    let Some(all) = text.and_then(|t| Json::read(&t)) else { return Vec::new() };
    let first = |name: &str| name.split([';', '(', ',']).next().unwrap_or("").trim().to_string();
    all.get("639-2").list().iter().map(|l| (first(l.get("name").str()), l.get("alpha_2").str().to_string())).filter(|l| !l.1.is_empty()).collect()
}

/// The codes of the languages that this computer is set to, and of those it
/// has keys for.
pub fn mine() -> Vec<String> {
    let mut v = said(["LC_ALL", "LC_MESSAGES", "LC_CTYPE", "LANG", "LANGUAGE"].iter().filter_map(|k| std::env::var(k).ok()));
    let keys = std::fs::read_to_string(dirs::config().join("kxkbrc")).unwrap_or_default();
    v.extend(typed(&keys));
    v.sort();
    v.dedup();
    v
}

/// "de_DE.UTF-8", or several as in "de:en".
fn said(all: impl Iterator<Item = String>) -> Vec<String> {
    all.flat_map(|l| l.split(':').filter_map(|l| l.split(['_', '.', '@']).next()).map(str::to_lowercase).collect::<Vec<_>>()).filter(|l| (2..4).contains(&l.len())).collect()
}

/// What is written with the keys that KDE has been given, where those are not
/// for Latin letters.
fn typed(kxkbrc: &str) -> Vec<String> {
    const KEYS: &[(&str, &str)] = &[
        ("af", "ps"), ("ara", "ar"), ("bg", "bg"), ("by", "be"), ("eg", "ar"), ("gr", "el"), ("in", "hi"), ("iq", "ar"), ("ir", "fa"), ("jp", "ja"), ("kg", "ky"), ("kr", "ko"), ("kz", "kk"),
        ("mk", "mk"), ("mn", "mn"), ("np", "ne"), ("pk", "ur"), ("rs", "sr"), ("ru", "ru"), ("sy", "ar"), ("th", "th"), ("tj", "tg"), ("ua", "uk"),
    ];
    let list = kxkbrc.lines().find_map(|l| l.strip_prefix("LayoutList=")).unwrap_or("");
    list.split(',').filter_map(|k| KEYS.iter().find(|(n, _)| *n == k.trim())).map(|(_, l)| l.to_string()).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn knows_the_languages_here() {
        let said = |t: &str| super::said(std::iter::once(t.to_string()));
        assert_eq!([said("de_DE.UTF-8"), said("C"), said("fa:en_GB")], [vec!["de"], vec![], vec!["fa", "en"]]);
        assert_eq!(super::typed("[Layout]\nLayoutList=us,ir,ru\nUse=true\n"), ["fa", "ru"]);
    }
}
