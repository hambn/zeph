//! How well a name fits what was typed, and where it does.

use std::ops::Range;

/// Lowercase, without accents, so "pokemon" finds "Pokémon".
pub fn fold(s: &str) -> String {
    s.chars().flat_map(folded).collect()
}

pub(crate) fn folded(c: char) -> impl Iterator<Item = char> {
    c.to_lowercase()
        .map(|c| match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'è'..='ë' | 'ē' | 'ę' | 'ě' => 'e',
            'ì'..='ï' | 'ī' | 'ı' => 'i',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
            'ś' | 'š' | 'ş' => 's',
            'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
            'ý' | 'ÿ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            'ي' => 'ی',
            'ك' => 'ک',
            c => c,
        })
        .filter(|c| !matches!(c, '\u{300}'..='\u{36f}'))
}

/// What was typed without the quotes around it, and whether there were any:
/// then only all of it, just so, counts. The last one may still be missing.
/// Other quotes are looked for like any letter.
pub fn quoted(text: &str) -> (&str, bool) {
    let t = text.trim();
    let inner = t.strip_prefix('"').map(|r| r.strip_suffix('"').unwrap_or(r)).filter(|r| !r.contains('"') && !r.trim().is_empty());
    (inner.unwrap_or(t).trim(), inner.is_some())
}

/// Each word of a text. The halves of a Persian one count as two.
pub fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || c == '\u{200c}').filter(|w| !w.is_empty())
}

/// How many bytes from there on are space between words.
fn space(t: &[u8], from: usize) -> usize {
    let mut i = from;
    loop {
        i += match t.get(i..) {
            Some([c, ..]) if c.is_ascii_whitespace() => 1,
            Some([0xc2, 0xa0, ..]) => 2,
            Some([0xe2, 0x80, 0x8c, ..]) => 3,
            _ => return i - from,
        };
    }
}

/// Where the next word may begin when one ended at `i`. On a new line that may
/// be after what makes it a comment or a list, too.
pub fn next_word(t: &[u8], i: usize) -> [Option<usize>; 2] {
    let n = space(t, i);
    if n == 0 {
        return [None; 2];
    }
    let next = i + n;
    let signs = if t[i..next].contains(&b'\n') { t[next..].iter().take_while(|c| b"#/*;>-|%!".contains(c)).count() } else { 0 };
    [Some(next), (signs > 0).then(|| next + signs + space(t, next + signs))]
}

/// Which parts of a text are what was looked for: all of it where it is there,
/// or else each of its words. In their order, and none in another.
pub fn marks(typed: &str, text: &str) -> Vec<Range<usize>> {
    let alike = |c: char| match c {
        '’' | '‘' => '\'',
        '“' | '”' => '"',
        c => c,
    };
    let (typed, exact) = quoted(typed);
    let typed: String = fold(typed).chars().map(alike).collect();
    if typed.is_empty() || text.is_empty() {
        return Vec::new();
    }
    let (mut low, mut from) = (String::with_capacity(text.len()), Vec::with_capacity(text.len() + 1));
    for (i, c) in text.char_indices() {
        folded(c).map(alike).for_each(|c| low.push(c));
        from.resize(low.len(), i);
    }
    from.push(text.len());
    let (all, t) = (words(&typed).collect::<Vec<_>>(), low.as_bytes());
    let mut out: Vec<Range<usize>> = Vec::new();
    // Where the words that come next end.
    let follow = |at: usize| all[1..].iter().try_fold(at, |at, w| next_word(t, at).into_iter().flatten().find(|i| t[*i..].starts_with(w.as_bytes())).map(|i| i + w.len()));
    let alone = |r: &Range<usize>| [low[..r.start].chars().next_back(), low[r.end..].chars().next()].map(|c| !c.is_some_and(char::is_alphanumeric));
    if all.len() > 1 || exact {
        out.extend(low.match_indices(all[0]).filter_map(|(i, w)| Some(i..follow(i + w.len())?)));
    }
    if out.is_empty() && !exact {
        let mut each = |w: &str| {
            let (n, sign) = (w.chars().count(), !w.contains(char::is_alphanumeric));
            if sign && n == 1 && all.len() > 1 {
                return;
            }
            // Short ones are in the middle of everything.
            let fits = |r: &Range<usize>| match alone(r) {
                _ if sign || n > 3 => true,
                [before, after] => before && (n > 2 || after),
            };
            out.extend(low.match_indices(w).map(|(i, w)| i..i + w.len()).filter(fits));
        };
        for w in &all {
            each(w);
            // "music/live" is a name in a folder.
            w.split('/').filter(|p| p.len() < w.len() && !p.is_empty()).for_each(&mut each);
        }
    }
    out.sort_by_key(|r| (r.start, r.end));
    let mut one: Vec<Range<usize>> = Vec::new();
    for r in out.into_iter().map(|r| from[r.start]..from[r.end]) {
        match one.last_mut() {
            Some(l) if r.start <= l.end => l.end = l.end.max(r.end),
            _ => one.push(r),
        }
    }
    one
}

fn boundary(b: &[u8], i: usize) -> bool {
    i == 0 || (!b[i - 1].is_ascii_alphanumeric() && b[i - 1] < 128)
}

/// Both sides already folded. From 0 (no) to 100 (the very name).
pub fn score(q: &str, name: &str) -> f32 {
    if q.is_empty() || name.is_empty() {
        return 0.0;
    }
    let (qb, nb) = (q.as_bytes(), name.as_bytes());
    let short = 6.0 * qb.len() as f32 / nb.len().max(qb.len()) as f32;
    if name == q {
        return 100.0;
    }
    if name.starts_with(q) {
        return 88.0 + short;
    }
    let mut inside = false;
    for (i, _) in name.match_indices(q) {
        if boundary(nb, i) || qb[0].is_ascii_punctuation() {
            return 76.0 + short;
        }
        inside = true;
    }
    if q.contains(' ') {
        // Several words, in any order: as good as the worst of them.
        let parts: Vec<f32> = q.split(' ').filter(|w| !w.is_empty()).map(|w| score(w, name)).collect();
        if !parts.is_empty() && parts.iter().all(|s| *s >= 45.0) {
            return parts.iter().copied().fold(100.0, f32::min) - 4.0;
        }
    }
    let initials: Vec<u8> = (0..nb.len()).filter(|&i| boundary(nb, i) && nb[i].is_ascii_alphanumeric()).map(|i| nb[i]).collect();
    if qb.len() > 1 && initials.starts_with(qb) {
        return 70.0 + short;
    }
    if inside {
        return 55.0 + short;
    }
    if qb.len() < 2 {
        return 0.0;
    }
    // The letters in order, rewarding those that follow on or begin a word.
    let (mut i, mut last, mut good, mut first) = (0, usize::MAX, 0.0, 0);
    for (j, c) in nb.iter().enumerate() {
        if i < qb.len() && *c == qb[i] {
            if i == 0 {
                first = j;
            }
            good += if boundary(nb, j) { 1.0 } else if last != usize::MAX && last + 1 == j { 0.8 } else { 0.25 };
            last = j;
            i += 1;
        }
    }
    if i == qb.len() && boundary(nb, first) {
        let k = good / qb.len() as f32;
        if k > 0.62 {
            return 24.0 + 24.0 * k + short * 0.5;
        }
    }
    if qb.len() >= 4 && q.is_ascii() {
        // One slip of the finger, against the start of each word.
        for w in name.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() + 1 >= qb.len() && w.is_ascii()) {
            if near(qb, w.as_bytes()) {
                return 34.0 + short;
            }
        }
    }
    0.0
}

/// Whether `q` is the start of `w` with one letter wrong, missing, extra or
/// swapped with its neighbour.
fn near(q: &[u8], w: &[u8]) -> bool {
    let i = q.iter().zip(w).take_while(|(a, b)| a == b).count();
    if i == 0 || i == q.len() {
        return i > 0;
    }
    let begins = |a: &[u8], b: &[u8]| b.starts_with(a);
    begins(&q[i + 1..], w.get(i + 1..).unwrap_or(&[]))
        || begins(&q[i + 1..], &w[i.min(w.len())..])
        || begins(&q[i..], w.get(i + 1..).unwrap_or(&[]))
        || (i + 1 < q.len() && i + 1 < w.len() && q[i] == w[i + 1] && q[i + 1] == w[i] && begins(&q[i + 2..], &w[i + 2..]))
}

const PERSIAN: &str = "ضصثقفغعهخحجچشسیبلاتنمکگظطزرذدپو";
const LATIN: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,";

/// What the same keys would have typed on a Latin layout, for when the wrong
/// one was active.
pub fn to_latin(s: &str) -> Option<String> {
    let mut changed = false;
    let out = s
        .chars()
        .map(|c| {
            if let Some(i) = PERSIAN.chars().position(|p| p == c) {
                changed = true;
                LATIN.as_bytes()[i] as char
            } else if ('۰'..='۹').contains(&c) {
                changed = true;
                (b'0' + (c as u32 - '۰' as u32) as u8) as char
            } else {
                c
            }
        })
        .collect();
    changed.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order() {
        let s = |q, n: &str| score(q, &fold(n));
        assert!(s("fire", "Firefox") > s("fire", "Campfire"));
        assert!(s("code", "Visual Studio Code") > s("code", "Decoder"));
        assert!(s("vsc", "Visual Studio Code") > 60.0);
        assert!(s("frefox", "Firefox") > 30.0 && s("fierfox", "Firefox") > 30.0 && s("firefxo", "Firefox") > 30.0);
        assert!(s("ffox", "Firefox") > 0.0);
        assert_eq!(s("zebra", "Firefox"), 0.0);
        assert!(s("studio visual", "Visual Studio Code") > 60.0);
        assert!(s("pokemon", "Pokémon") == 100.0);
        assert_eq!(to_latin("بهقثبخط").unwrap(), "firefox");
    }

    #[test]
    fn quotes_are_only_those_around_it() {
        assert_eq!(quoted(" \"a b\" "), ("a b", true));
        assert_eq!(quoted("\"a b"), ("a b", true));
        for t in ["\"", "\"\"", "\"tmi\" is (!)", "x=\"base\"", "say \"hi\"", "\"a\" or \"b\""] {
            assert_eq!(quoted(t), (t, false));
        }
    }

    #[test]
    fn marks_what_was_looked_for() {
        let m = |q: &str, t: &str| marks(q, t).into_iter().map(|r| t[r].to_string()).collect::<Vec<_>>();
        assert_eq!(m("\"version\"", "ADD VERSION NUMBER(10); version"), ["VERSION", "version"]);
        assert_eq!(m("pokemon", "The Poke\u{301}mon, Pokémon"), ["Poke\u{301}mon", "Pokémon"]);
        // All of it, or else each.
        assert_eq!(m("deep sea", "Sea, deep. The deep\tSea"), ["deep\tSea"]);
        assert_eq!(m("deep sea", "Sea, deep"), ["Sea", "deep"]);
        assert_eq!(m("\"deep sea\"", "Sea, deep"), Vec::<String>::new());
        // Over two lines of a comment.
        assert_eq!(m("accurate timing", "# getting accurate\n    # timing now"), ["accurate\n    # timing"]);
        assert_eq!(m("a - b", "a\n- b"), ["a\n- b"]);
        // Signs are what they are.
        for q in ["=\"base\"", "(!)", "tcp-remote-port=4500", "it's", "a?b", "`x`", "c:\\d", "\"tmi\" is", "!="] {
            assert_eq!(m(q, &format!("so {q}, then")), [q]);
        }
        assert_eq!(m("?", "what? yes?"), ["?", "?"]);
        assert_eq!(m("it's \"so\"", "It’s “so”"), ["It’s “so”"]);
        // Short words alone, or where one begins.
        assert_eq!(m("u2 one", "U2, one; u20 bone"), ["U2, one".split_at(2).0, "one"]);
        assert_eq!(m("music/live", "Live at Music"), ["Live", "Music"]);
        assert_eq!(m("کتاب", "می\u{200c}خواهم كتاب"), ["كتاب"]);
        assert_eq!(m("می خواهم", "می\u{200c}خواهم كتاب"), ["می\u{200c}خواهم"]);
        assert_eq!((m("", "x"), m("x", ""), m("  ", "a b")), (vec![], vec![], vec![]));
    }
}
