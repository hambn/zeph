//! Finding files by what they say about themselves.

use super::super::details::{LIST, Line};
use super::super::list::Part;
use super::super::tags::DOT;
use super::super::{Hit, Item};
use super::{Best, Query, across, begins, item, lately, open};
use std::path::Path;
use sys::seek::Word;

/// So many are asked for their age or size, when that counts.
const ASKED: usize = 4000;

/// The best of them that are still there.
pub fn look(q: &Query, base: &Path, limit: usize) -> Vec<Hit> {
    if q.words.is_empty() {
        return Vec::new();
    }
    let whole = Word::new(q.text.as_bytes());
    let keep = if q.want.looks() { ASKED } else { limit * 2 };
    let part = |b: &mut Best<Hit>, p: &Part, _| {
        if q.enters(p.dir) {
            each(q, &whole, p, b);
        }
    };
    let mut all: Vec<(f32, Hit)> = across(q, &open(base, LIST), || Best::new(keep, f32::MIN), part, &mut || {}).into_iter().flat_map(|b| b.all).collect();
    // The songs of an album in their order, and not by which second they are from.
    all.sort_by(|a, b| b.0.round().total_cmp(&a.0.round()).then_with(|| a.1.item.path.cmp(&b.1.item.path)));
    let there = |h: &Hit| std::fs::symlink_metadata(&h.item.path).is_ok_and(|m| q.want.facts(&m, q.now));
    all.into_iter().map(|h| h.1).filter(there).take(limit).collect()
}

fn each(q: &Query, whole: &Word, p: &Part, best: &mut Best<Hit>) {
    let placed = q.placed(p.dir);
    // One that is not in the path has to be in the line.
    let missing = (0..q.words.len()).find(|i| placed >> i & 1 == 0);
    for i in missing.map_or(0..q.words.len(), |i| i..i + 1) {
        let mut at = 0;
        while let Some(hit) = q.words[i].1.find(p.names, at) {
            let start = p.names[..hit].iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
            let end = p.names[hit..].iter().position(|c| *c == b'\n').map_or(p.names.len(), |i| hit + i);
            at = end;
            let Some(l) = Line::of(&p.names[start..end]) else { continue };
            let Some((s, line)) = judge(q, whole, &l, placed) else { continue };
            let now = q.now.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let s = s + lately(now.saturating_sub(l.time) as f32 / 86400.0);
            if s > best.floor && q.want.name(false, &l.name.to_lowercase()) && !best.all.iter().any(|b| is(&b.1.item, p.dir, l.name)) {
                best.add(s, Hit { item: item(p.dir, l.name, false), line, at: 0 });
            }
        }
    }
}

/// Whether this is the same file, found by another word before.
fn is(i: &Item, dir: &str, name: &str) -> bool {
    i.name == name && i.path.strip_suffix(name).is_some_and(|d| d.trim_end_matches('/') == dir.trim_end_matches('/'))
}

/// How a word is in a text: as one of its own, at the beginning of one or
/// anywhere. Short ones are in everything, so they have to stand alone, unless
/// there is a sign in them.
fn has(text: &str, word: &(String, Word)) -> Option<bool> {
    let (w, find) = word;
    if w.chars().count() > 2 || w.contains(|c: char| !c.is_alphanumeric()) {
        return begins(text.as_bytes(), find).filter(|b| *b || w.len() > 3);
    }
    text.split(|c: char| !c.is_alphanumeric()).any(|t| t.eq_ignore_ascii_case(w)).then_some(true)
}

/// How good a file is, and what of it to show.
fn judge(q: &Query, whole: &Word, l: &Line, placed: u32) -> Option<(f32, String)> {
    let [name, shown, more] = l.plain.unwrap_or([l.name, l.shown, l.more]);
    let (mut told, mut named, mut loose) = (0, 0, 0);
    // What only the hidden part tells is shown too.
    let mut hidden = None;
    for (i, w) in q.words.iter().enumerate() {
        let is_named = has(name, w).is_some();
        named += is_named as usize;
        let (a, b) = (has(shown, w), has(more, w));
        match a.max(b) {
            Some(first) if first || !is_named => {
                told += 1;
                loose += !first as usize;
                if a.is_none() || a < b {
                    hidden = hidden.or(Some(i));
                }
            }
            _ if is_named || placed >> i & 1 == 1 => {}
            _ => return None,
        }
    }
    // By its name it was found already.
    if told == 0 || named == q.words.len() && !q.exact {
        return None;
    }
    let phrase = [shown, more].iter().filter_map(|t| begins(t.as_bytes(), whole)).max();
    if q.exact && phrase.is_none() {
        return None;
    }
    let is_all = |t: &str| t.split(DOT).any(|t| t.eq_ignore_ascii_case(&q.text));
    let mut s = match phrase {
        _ if is_all(shown) || is_all(more) => 100.0,
        Some(true) => 85.0,
        _ if told == q.words.len() => 70.0,
        _ => 55.0,
    };
    s -= 15.0 * loose as f32 / q.words.len() as f32 + if hidden.is_some() { 8.0 } else { 0.0 };
    let line = match hidden.and_then(|i| more.split(DOT).position(|t| has(t, &q.words[i]).is_some())).and_then(|i| l.more.split(DOT).nth(i)) {
        Some(m) if l.shown.is_empty() => m.to_string(),
        Some(m) => format!("{m}{DOT}{}", l.shown),
        None if l.shown.is_empty() => l.more.to_string(),
        None => l.shown.to_string(),
    };
    Some((s, line))
}

#[cfg(test)]
mod tests {
    use super::super::super::details::tests::follow;
    use super::super::super::index::Tells;
    use super::super::super::scene::Scene;
    use super::super::super::tags::tests::{flac, mp3, paper, photo};
    use super::super::Want;

    #[test]
    fn files_are_found_by_what_they_say() {
        let s = Scene::new("said", Tells::Time);
        s.put("Music/01.mp3", &mp3("Björk", "Jóga", "Homogenic"));
        s.put("Music/02 bjork.mp3", &mp3("Björk", "Hunter", "Homogenic"));
        s.put("Music/03.flac", &flac(&["ARTIST=U2", "TITLE=One", "ALBUM=Achtung Baby", "GENRE=Rock"]));
        s.put("Photos/IMG_1.jpg", &photo("Canon", "Canon EOS R5", "2023:06:14 12:00:00"));
        s.put("Papers/scan.pdf", &paper(b"(The Deep Sea and Its Currents)", "A. Writer"));
        s.file("Papers/current.txt");
        assert!(follow(&s));
        let find = |q: &str| -> Vec<String> { s.found(q, &Want::default(), &[]).details.into_iter().map(|h| h.item.path[s.home.len() + 1..].to_string()).collect() };
        // By its name it is found already.
        assert_eq!(find("bjork"), ["Music/01.mp3"]);
        assert_eq!(find("BJÖRK jóga"), ["Music/01.mp3"]);
        assert_eq!(find("homogenic").len(), 2);
        assert_eq!(s.found("jog", &Want::default(), &[]).details[0].line, "Björk · Jóga · Homogenic · 1995");
        // Short words only as a whole.
        assert_eq!(find("u2"), ["Music/03.flac"]);
        assert_eq!(find("on").len(), 0);
        // In the middle of a word, when it is long enough.
        assert_eq!(find("tung"), ["Music/03.flac"]);
        assert_eq!(find("tun").len(), 0);
        // Signs are looked for as they are, but one between words may be missing.
        s.put("Music/04.mp3", &mp3("AC/DC", "What's Next? (Live!)", "\"Hits\" & More; #1"));
        assert!(follow(&s));
        for q in ["what's", "next?", "(live!)", "\"hits\"", "& more", "more;", "#1", "\"hits\" & more", "next - live!", "ac/dc", "ac/dc next"] {
            assert_eq!(find(q), ["Music/04.mp3"], "{q}");
        }
        assert_eq!(find("next!").len(), 0);
        // A word may be that of the folder or of the file.
        assert_eq!(find("photos canon"), ["Photos/IMG_1.jpg"]);
        assert_eq!(find("img canon"), ["Photos/IMG_1.jpg"]);
        assert_eq!(find("photos img").len(), 0);
        assert_eq!(find("canon zebra").len(), 0);
        for when in ["2023", "june 2023", "jun 2023", "2023-06-14"] {
            assert_eq!(find(when), ["Photos/IMG_1.jpg"], "{when}");
        }
        // Just so, or not at all.
        assert_eq!(find("sea deep"), ["Papers/scan.pdf"]);
        assert_eq!(find("\"deep sea\""), ["Papers/scan.pdf"]);
        assert_eq!(find("\"sea deep\"").len(), 0);
        // Names go first, and both are told.
        let all = s.found("current", &Want::default(), &[]);
        assert_eq!((all.files.len(), all.files[0].name.as_str(), all.details.len()), (1, "current.txt", 1));
        // Narrowed down.
        let ends = Want { ends: vec!["flac".into()], ..Default::default() };
        assert_eq!(s.found("rock", &ends, &[]).details.len(), 1);
        assert_eq!(s.found("canon", &ends, &[]).details.len(), 0);
        assert_eq!(s.found("canon", &Want { over: Some(1 << 30), ..Default::default() }, &[]).details.len(), 0);
        assert_eq!(s.found("canon", &Want { under: Some(s.at("Music")), ..Default::default() }, &[]).details.len(), 0);
        // One that is gone is not shown, even before the list knows.
        std::fs::remove_file(s.at("Photos/IMG_1.jpg")).unwrap();
        assert_eq!(find("canon").len(), 0);
    }
}
