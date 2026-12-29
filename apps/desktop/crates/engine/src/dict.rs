//! A dictionary: what a word means, how it sounds and where it is from.
//! Put together from Wiktionary and from the Free Dictionary, and kept, so
//! that a word is fetched only once.

use crate::json::Json;
use crate::net::{fetch, kept, plain};
use crate::web::{encode, encode_path};
use std::thread;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Word {
    pub word: String,
    /// The word in its syllables, where known.
    pub syllables: String,
    /// Where it is said so, and how: "UK", "/ˈmɒnək/".
    pub sounds: Vec<(String, String)>,
    /// A recording.
    pub audio: String,
    pub origins: Vec<String>,
    pub entries: Vec<Entry>,
    pub same: Vec<String>,
    pub opposite: Vec<String>,
    pub notes: Vec<String>,
    /// Words that begin alike.
    pub near: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// Noun, verb and so on, with the language if it is not English.
    pub part: String,
    /// Its other forms: "plural monarchs".
    pub forms: String,
    pub senses: Vec<Sense>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sense {
    pub meaning: String,
    pub examples: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Both,
    Wiktionary,
    Free,
}

struct Links {
    entries: String,
    text: String,
    free: String,
    near: String,
}

fn links(word: &str) -> Links {
    let w = word.trim();
    Links {
        entries: format!("https://en.wiktionary.org/api/rest_v1/page/definition/{}", encode_path(&w.replace(' ', "_")).replace('/', "%2F")),
        text: format!("https://en.wiktionary.org/w/api.php?action=query&prop=extracts&explaintext=1&format=json&formatversion=2&redirects=1&titles={}", encode(w)),
        free: format!("https://api.dictionaryapi.dev/api/v2/entries/en/{}", encode_path(w).replace('/', "%2F")),
        near: format!("https://en.wiktionary.org/w/api.php?action=opensearch&search={}&limit=20&namespace=0&format=json", encode(w)),
    }
}

/// What was fetched of a word before, without asking anyone.
pub fn known(word: &str, source: Source) -> Option<Word> {
    let l = links(word);
    let read = |u: &str| kept(u, false).ok().unwrap_or_default();
    let w = put_together(word, &read(&l.entries), &read(&l.text), &read(&l.free), &read(&l.near), source);
    (!w.entries.is_empty()).then_some(w)
}

/// Look a word up. The error may come with words that are spelled alike.
pub fn look(word: &str, source: Source) -> Result<Word, (String, Vec<String>)> {
    let l = links(word);
    let (wiktionary, free) = (source != Source::Free, source != Source::Wiktionary);
    let (entries, text, other, near) = thread::scope(|s| {
        let get = |on: bool, u: &str| {
            let u = u.to_string();
            on.then(|| s.spawn(move || kept(&u, true)))
        };
        let (a, b, c, d) = (get(wiktionary, &l.entries), get(wiktionary, &l.text), get(free, &l.free), get(true, &l.near));
        let end = |h: Option<thread::ScopedJoinHandle<Result<String, String>>>| h.map_or(Err("Nothing found".into()), |h| h.join().unwrap_or_else(|_| Err("It could not be read".into())));
        (end(a), end(b), end(c), end(d))
    });
    let text_of = |r: &Result<String, String>| r.clone().unwrap_or_default();
    let w = put_together(word, &text_of(&entries), &text_of(&text), &text_of(&other), &text_of(&near), source);
    if !w.entries.is_empty() {
        return Ok(w);
    }
    // Names of things are written small there, people's names are not.
    if word.chars().any(char::is_uppercase) {
        return look(&word.to_lowercase(), source);
    }
    match [entries, other].into_iter().filter_map(Result::err).find(|e| e != "Nothing found") {
        Some(e) => Err((e, Vec::new())),
        None => {
            let like = fetch(&format!("{}&profile=fuzzy", l.near.replace("limit=20", "limit=8"))).map(|t| names(&t, word)).unwrap_or_default();
            Err((format!("No entry for “{}”", word.trim()), like))
        }
    }
}

fn put_together(word: &str, entries: &str, text: &str, free: &str, near: &str, source: Source) -> Word {
    let mut w = Word { word: word.trim().into(), ..Word::default() };
    if source != Source::Free {
        read_entries(&mut w, entries);
        if let Some(t) = Json::read(text).as_ref().and_then(|j| j.get("query").get("pages").list().first()).map(|p| p.get("extract").str()) {
            read_text(&mut w, t);
        }
    }
    if source != Source::Wiktionary {
        read_free(&mut w, free);
    }
    w.near = names(near, word);
    for l in [&mut w.same, &mut w.opposite] {
        let mut seen: Vec<String> = Vec::new();
        l.retain(|x| x.len() < 40 && !x.eq_ignore_ascii_case(&w.word) && !seen.contains(x) && {
            seen.push(x.clone());
            true
        });
        l.truncate(12);
    }
    w
}

fn names(body: &str, word: &str) -> Vec<String> {
    Json::read(body).map(|j| j.list().get(1).map(|l| l.list().iter().map(|n| n.str().to_string()).filter(|n| !n.eq_ignore_ascii_case(word.trim())).collect()).unwrap_or_default()).unwrap_or_default()
}

/// The meanings, from Wiktionary's own service for them.
fn read_entries(w: &mut Word, body: &str) {
    let Some(j) = Json::read(body) else { return };
    let Json::Map(all) = &j else { return };
    let read = |code: &str, list: &Json, named: bool| -> Vec<Entry> {
        list.list().iter().map(|e| Entry {
            part: if named { format!("{} · {}", e.get("partOfSpeech").str(), Some(e.get("language").str()).filter(|l| !l.is_empty()).unwrap_or(code)) } else { e.get("partOfSpeech").str().into() },
            forms: String::new(),
            senses: e.get("definitions").list().iter().map(|d| Sense {
                meaning: plain(d.get("definition").str()),
                examples: d.get("examples").list().iter().map(|x| plain(x.str())).filter(|x| !x.is_empty() && x.len() < 400).take(2).collect(),
            }).filter(|s| !s.meaning.is_empty()).collect(),
        }).filter(|e: &Entry| !e.senses.is_empty()).collect()
    };
    w.entries = read("English", j.get("en"), false);
    if w.entries.is_empty() {
        w.entries = all.iter().filter(|(k, _)| k != "en").flat_map(|(k, v)| read(k, v, true)).take(6).collect();
    }
}

const PARTS: &[&str] = &["Noun", "Verb", "Adjective", "Adverb", "Proper noun", "Pronoun", "Preposition", "Conjunction", "Interjection", "Determiner", "Article", "Numeral", "Phrase", "Prefix", "Suffix", "Particle", "Idiom", "Proverb", "Contraction", "Symbol", "Letter", "Prepositional phrase"];

/// The rest, from the page as plain text.
fn read_text(w: &mut Word, text: &str) {
    let mut english = false;
    let mut head = "";
    let mut fresh = false;
    // How often each part of speech came by, to match it with its entry.
    let mut seen: Vec<&str> = Vec::new();
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(h) = l.strip_prefix("==").and_then(|h| h.strip_suffix("==")) {
            if !h.starts_with('=') {
                english = h.trim() == "English";
            }
            head = h.trim_matches('=').trim();
            fresh = true;
            continue;
        }
        if !english {
            continue;
        }
        let list = |s: &str| -> Vec<String> { s.split([',', ';']).map(|x| x.split('(').next().unwrap_or("").trim().to_string()).filter(|x| !x.is_empty()).collect() };
        if head.starts_with("Etymology") {
            if w.origins.len() < 3 && l.len() > 12 {
                w.origins.push(l.into());
            }
        } else if head == "Pronunciation" {
            if let Some((place, said)) = l.split_once("IPA(key):") {
                let place = place.trim().trim_end_matches(':').trim_matches(['(', ')', ' ']).to_string();
                let said = said.split([',', ' ']).find(|s| s.starts_with(['/', '['])).unwrap_or("").to_string();
                if !said.is_empty() && w.sounds.len() < 3 && w.sounds.iter().all(|s| s.1 != said) {
                    w.sounds.push((place, said));
                }
            } else if let Some(h) = l.strip_prefix("Hyphenation:") {
                w.syllables = h.split([',', '(']).next().unwrap_or("").trim().replace('‧', "·");
            }
        } else if PARTS.contains(&head) {
            if fresh {
                let n = seen.iter().filter(|p| **p == head).count();
                seen.push(head);
                if let (Some(e), Some((_, f))) = (w.entries.iter_mut().filter(|e| e.part.eq_ignore_ascii_case(head)).nth(n), l.split_once('(')) {
                    e.forms = f.trim_end_matches(')').into();
                }
            } else if let Some(s) = l.strip_prefix("Synonyms:").or_else(|| l.strip_prefix("Synonym:")) {
                w.same.extend(list(s));
            } else if let Some(s) = l.strip_prefix("Antonyms:").or_else(|| l.strip_prefix("Antonym:")) {
                w.opposite.extend(list(s));
            }
        } else if head == "Synonyms" {
            w.same.extend(list(l.rsplit(": ").next().unwrap_or(l)));
        } else if head == "Antonyms" {
            w.opposite.extend(list(l.rsplit(": ").next().unwrap_or(l)));
        } else if head == "Usage notes" && w.notes.len() < 2 && l.len() > 20 {
            w.notes.push(l.into());
        }
        fresh = false;
    }
}

fn read_free(w: &mut Word, body: &str) {
    let Some(j) = Json::read(body) else { return };
    let bare = w.entries.is_empty();
    for e in j.list() {
        for p in e.get("phonetics").list() {
            let (said, audio) = (p.get("text").str(), p.get("audio").str());
            if w.audio.is_empty() && audio.starts_with("https://") {
                w.audio = audio.into();
            }
            if !said.is_empty() && w.sounds.len() < 2 && w.sounds.iter().all(|s| s.1 != said) {
                let place = ["-uk", "-us", "-au"].iter().find(|k| audio.contains(**k)).map_or(String::new(), |k| k[1..].to_uppercase());
                w.sounds.push((place, said.into()));
            }
        }
        for m in e.get("meanings").list() {
            let words = |v: &Json| v.list().iter().map(|s| s.str().to_string()).collect::<Vec<_>>();
            w.same.extend(words(m.get("synonyms")));
            w.opposite.extend(words(m.get("antonyms")));
            if bare {
                let part = m.get("partOfSpeech").str();
                let senses: Vec<Sense> = m.get("definitions").list().iter().map(|d| Sense { meaning: d.get("definition").str().into(), examples: Some(d.get("example").str().to_string()).filter(|x| !x.is_empty()).into_iter().collect() }).filter(|s| !s.meaning.is_empty()).collect();
                if !senses.is_empty() {
                    let part = part.chars().next().map(|c| c.to_uppercase().collect::<String>() + &part[c.len_utf8()..]).unwrap_or_default();
                    w.entries.push(Entry { part, forms: String::new(), senses });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn puts_a_word_together() {
        let entries = r#"{"en":[{"partOfSpeech":"Noun","language":"English","definitions":[{"definition":""},{"definition":"A <b>ruler</b>.","examples":["one"]}]}]}"#;
        let text = r#"{"query":{"pages":[{"extract":"== English ==\n\n=== Etymology ===\nFrom Middle French monarque.\n\n=== Pronunciation ===\n(UK) IPA(key): /ˈmɒnək/, /x/\nHyphenation: mon‧arch\n\n=== Noun ===\nmonarch (plural monarchs)\n\nA ruler.\nSynonym: sovereign\n\n== Dutch ==\n=== Etymology ===\nFrom Middle Dutch."}]}}"#;
        let free = r#"[{"phonetics":[{"text":"/ˈmɑnɑɹk/","audio":"https://a/monarch-us.mp3"}],"meanings":[{"partOfSpeech":"noun","definitions":[{"definition":"X"}],"synonyms":["sovereign","despot"]}]}]"#;
        let w = put_together("monarch", entries, text, free, r#"["monarch",["monarch","monarchy"],[],[]]"#, Source::Both);
        assert_eq!((w.entries.len(), w.entries[0].forms.as_str(), w.entries[0].senses[0].meaning.as_str()), (1, "plural monarchs", "A ruler."));
        assert_eq!((w.syllables.as_str(), w.origins.len(), w.near.clone()), ("mon·arch", 1, vec!["monarchy".to_string()]));
        assert_eq!(w.sounds, [("UK".to_string(), "/ˈmɒnək/".to_string()), ("US".into(), "/ˈmɑnɑɹk/".into())]);
        assert_eq!(w.same, ["sovereign", "despot"]);
        assert_eq!(put_together("monarch", entries, text, free, "", Source::Free).entries[0].part, "Noun");
        let other = put_together("x", r#"{"nl":[{"partOfSpeech":"Noun","language":"Dutch","definitions":[{"definition":"y"}]}]}"#, "", "", "", Source::Both);
        assert_eq!(other.entries[0].part, "Noun · Dutch");
    }
}
