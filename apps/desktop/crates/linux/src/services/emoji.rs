//! The lists of emoji that other programs keep on the disk. They grow with the
//! system's updates.

use engine::dirs;
use engine::emoji::Known;

pub fn known() -> Vec<Known> {
    let read = |name: &str| dirs::data().iter().find_map(|d| std::fs::read(d.join(name)).ok());
    if let Some(v) = read("plasma/emoji/en.dict").and_then(|d| plasma(&d)) {
        return v;
    }
    read("unicode/emoji/emoji-test.txt").map_or_else(Vec::new, |d| unicode(&String::from_utf8_lossy(&d)))
}

/// Takes numbers and texts from the start of what is left.
struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn number(&mut self) -> Option<usize> {
        let (n, rest) = self.0.split_first_chunk::<4>()?;
        self.0 = rest;
        usize::try_from(i32::from_le_bytes(*n)).ok()
    }

    fn text(&mut self) -> Option<String> {
        let n = self.number()?;
        let (t, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        String::from_utf8(t.to_vec()).ok()
    }
}

/// Plasma's dictionary: how long it is in four bytes, then the rest packed.
/// In it are the count and, for each, its text, name, group and words.
fn plasma(d: &[u8]) -> Option<Vec<Known>> {
    let d = sys::inflate::zlib(d.get(4..)?, 16 << 20)?;
    let mut r = Reader(&d);
    let mut out = Vec::new();
    for _ in 0..r.number()? {
        let (text, name, group) = (r.text()?, r.text()?, r.number()?);
        let words = (0..r.number()?).map(|_| r.text()).collect::<Option<Vec<_>>>()?.join(" ");
        // The third group holds the parts others are made of, such as tones.
        match group {
            1 | 2 => out.push(Known { text, name, words, group: group as u8 - 1 }),
            4..=10 => out.push(Known { text, name, words, group: group as u8 - 2 }),
            _ => {}
        }
    }
    Some(out)
}

/// Unicode's own list, with lines such as
/// "1F600 ; fully-qualified # 😀 E1.0 grinning face".
fn unicode(t: &str) -> Vec<Known> {
    let mut out = Vec::new();
    // Every heading that is not for parts begins the next group.
    let (mut groups, mut parts) = (0u8, false);
    for l in t.lines() {
        if let Some(g) = l.strip_prefix("# group: ") {
            parts = g == "Component";
            groups += !parts as u8;
        } else if let Some((_, l)) = l.split_once("; fully-qualified").filter(|_| !parts && groups > 0) {
            let mut w = l.trim_start_matches([' ', '#']).splitn(3, ' ');
            if let (Some(text), Some(_), Some(name)) = (w.next(), w.next(), w.next()) {
                out.push(Known { text: text.into(), name: name.into(), words: String::new(), group: groups - 1 });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicodes_list() {
        let t = "# group: Smileys & Emotion\n1F600 ; fully-qualified     # 😀 E1.0 grinning face\n263A  ; unqualified # ☺ E0.6 smiling face\n\
            # group: Component\n1F3FB ; fully-qualified # 🏻 E1.0 light skin tone\n# group: Animals & Nature\n1F435 ; fully-qualified # 🐵 E0.6 monkey face\n";
        let v = unicode(t);
        assert_eq!(v.iter().map(|k| (k.name.as_str(), k.group)).collect::<Vec<_>>(), [("grinning face", 0), ("monkey face", 1)]);
        assert_eq!(v[0].text, "😀");
    }

    #[test]
    fn plasmas_list() {
        let mut d = Vec::new();
        let n = |d: &mut Vec<u8>, n: i32| d.extend(n.to_le_bytes());
        let t = |d: &mut Vec<u8>, t: &str| {
            d.extend((t.len() as i32).to_le_bytes());
            d.extend(t.as_bytes());
        };
        n(&mut d, 2);
        for (text, name, group) in [("🏻", "light skin tone", 3), ("🐵", "monkey face", 4)] {
            t(&mut d, text);
            t(&mut d, name);
            n(&mut d, group);
            n(&mut d, 2);
            t(&mut d, "a");
            t(&mut d, "b");
        }
        let mut packed = (d.len() as u32).to_be_bytes().to_vec();
        packed.extend(sys::inflate::deflate(&d));
        assert_eq!(plasma(&packed), Some(vec![Known { text: "🐵".into(), name: "monkey face".into(), words: "a b".into(), group: 2 }]));
        // Cut short, it is no list at all.
        let mut packed = vec![0; 4];
        packed.extend(sys::inflate::deflate(&d[..20]));
        assert_eq!(plasma(&packed), None);
    }
}
