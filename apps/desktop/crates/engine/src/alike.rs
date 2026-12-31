//! Text as it looks. What is read off a picture is right as far as anybody can
//! see, and yet may have a Latin A in a Russian word, a one for a small L, or
//! no space where there was little. So that and what is typed are compared in
//! a form in which all that looks the same is the same.

use std::sync::OnceLock;

/// Signs that are the same, with the one they are written as: small letters.
const SAME: &[(&str, &str)] = &[
    ("abcehijkmopstxy", "авсеніјкморѕтху"),
    ("e", "ёέ"),
    ("i", "їίϊΐ"),
    ("abehikmnoptxyz", "αβεηικμνορτχυζ"),
    ("ahoyy", "άήόύϋ"),
    ("o", "0"),
    ("l", "1|ł"),
    ("w", "ωώ"),
    ("m", "µ"),
    ("s", "ςσș"),
    ("t", "țţť"),
    ("d", "đðď"),
    ("g", "ğ"),
    ("a", "ạảấầẩẫậắằẳẵặə"),
    ("e", "ẹẻẽếềểễệ"),
    ("i", "ỉịĩ"),
    ("o", "ọỏốồổỗộớờởỡợơ"),
    ("u", "ụủứừửữựưũ"),
    ("y", "ỳỵỷỹ"),
    ("r", "ř"),
    ("ی", "ىئ"),
    ("ا", "أإآٱ"),
    ("و", "ؤ"),
    ("ه", "ةۀە"),
    ("'", "‘’‛′´ʼ׳`"),
    ("\"", "“”‟″״„«»"),
    ("-", "‐‑‒–—―−־"),
    (",", "‚،、"),
    (".", "。"),
    (";", "؛"),
    ("?", "؟"),
];

/// What a letter is written as beyond being small and without its accent.
fn as_one(c: char) -> Option<char> {
    Some(match c {
        // Wide ones, as Chinese has them.
        '！'..='～' => return as_one(char::from_u32(c as u32 - 0xfee0)?),
        '٠'..='٩' => digit(c as u32 - '٠' as u32),
        '۰'..='۹' => digit(c as u32 - '۰' as u32),
        // Marks of Arabic that are mostly left out, and lines to fill space.
        '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{640}' | '\u{200b}'..='\u{200f}' | '\u{ad}' | '\u{feff}' => return None,
        // Chinese, Japanese and Korean have none.
        '\u{3040}'..='\u{fdff}' => c,
        _ => {
            static ALL: OnceLock<Vec<(char, char)>> = OnceLock::new();
            let all = ALL.get_or_init(|| {
                let one = |one: &str, i: usize| one.chars().nth(i).or(one.chars().next()).unwrap_or(' ');
                let mut v: Vec<(char, char)> = SAME.iter().flat_map(|(o, all)| all.chars().enumerate().map(move |(i, c)| (c, one(o, i)))).collect();
                v.sort_unstable();
                v
            });
            all.binary_search_by_key(&c, |p| p.0).map_or(c, |i| all[i].1)
        }
    })
}

fn digit(n: u32) -> char {
    as_one((b'0' + n as u8) as char).unwrap_or('0')
}

/// Add a text to `out` as it looks. Lines stay lines.
pub fn put(text: &str, out: &mut Vec<u8>) {
    out.reserve(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        // Most of all text.
        let n = rest.bytes().position(|c| !c.is_ascii()).unwrap_or(rest.len());
        out.extend(rest.as_bytes()[..n].iter().map(|c| match c {
            b'0' => b'o',
            b'1' | b'|' => b'l',
            b'`' => b'\'',
            c => c.to_ascii_lowercase(),
        }));
        rest = &rest[n..];
        let Some(c) = rest.chars().next() else { break };
        rest = &rest[c.len_utf8()..];
        let mut b = [0; 4];
        crate::search::folded(c).filter_map(as_one).for_each(|c| out.extend(c.encode_utf8(&mut b).bytes()));
    }
}

pub fn alike(text: &str) -> String {
    let mut out = Vec::new();
    put(text, &mut out);
    String::from_utf8(out).unwrap_or_default()
}

/// Whether `word` is at the beginning of `text` with no more than one letter
/// wrong, missing or too many.
pub fn nearly(word: &[char], text: impl Iterator<Item = char> + Clone) -> bool {
    let same = |w: &[char], t: &mut dyn Iterator<Item = char>| w.iter().all(|c| t.next() == Some(*c));
    let mut t = text;
    for i in 0..word.len() {
        let before = t.clone();
        if t.next() == Some(word[i]) {
            continue;
        }
        let mut skipped = before.clone();
        skipped.next();
        return same(&word[i + 1..], &mut t.clone()) || same(&word[i..], &mut skipped) || same(&word[i + 1..], &mut before.clone());
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_looks_the_same_is_the_same() {
        for (a, b) in [
            ("Привет, МИР", "привeт, миp"),
            ("v1.0 |O", "VL.o l0"),
            ("“Don’t” – no", "\"don't\" - no"),
            ("می‌خواهم كتاب", "میخواهم کتاب"),
            ("۲۰۲۵ ٢٠٢٥", "2025 2025"),
            ("ＡＢＣ：１", "abc:1"),
            ("Trường Đại học", "truong dai hoc"),
            ("ΑΘΗΝΑ Αθήνα", "αθηνα αθηνα"),
            ("Çağrı Łódź", "cagri lodz"),
            ("مُحَمَّد", "محمد"),
        ] {
            assert_eq!(alike(a), alike(b), "{a} and {b}");
        }
        assert_ne!(alike("fail"), alike("fall"));
        assert_eq!(alike("a\nb"), "a\nb");
    }

    #[test]
    fn one_letter_may_be_wrong() {
        let near = |w: &str, t: &str| nearly(&w.chars().collect::<Vec<_>>(), t.chars());
        assert!(near("invoice", "invoice 7") && near("invoice", "invoce") && near("invoice", "invoiice") && near("invoice", "inv0ice") && near("invoice", "invoic"));
        assert!(!near("invoice", "invcoie") && !near("invoice", "inv") && !near("invoice", ""));
    }
}
