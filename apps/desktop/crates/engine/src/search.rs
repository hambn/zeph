//! How well a name fits what was typed.

/// Lowercase, without accents, so "pokemon" finds "Pokémon".
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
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
        .collect()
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
        if boundary(nb, i) {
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
}
