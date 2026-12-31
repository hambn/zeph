//! The signs a network knows, and turning what it saw into text.

/// Every sign by its number. The first is for "nothing".
pub struct Signs(Vec<String>);

impl Signs {
    /// From the file that is published with a network: a list under
    /// `character_dict`. The space comes after them.
    pub fn read(text: &str) -> Option<Signs> {
        let mut lines = text.split('\n').skip_while(|l| l.trim() != "character_dict:").skip(1).peekable();
        let mut all = vec![String::new()];
        while let Some(l) = lines.next_if(|l| l.trim_start_matches(' ').starts_with("- ")) {
            all.push(plain(l.trim_start_matches(' ')[2..].trim_end_matches('\r'))?);
        }
        all.push(" ".into());
        (all.len() > 2).then_some(Signs(all))
    }

    pub fn count(&self) -> usize {
        self.0.len()
    }

    /// What the signs say, in the order it is read in.
    pub fn text(&self, seen: &[(usize, f32)]) -> String {
        let s: String = seen.iter().filter_map(|s| self.0.get(s.0)).map(String::as_str).collect();
        let mut line: Vec<char> = s.chars().collect();
        if line.iter().any(|c| kind(*c) == Kind::Right) {
            line = from_right(line);
        }
        line.into_iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// What a value in a YAML list stands for.
fn plain(v: &str) -> Option<String> {
    if let Some(v) = v.strip_prefix('\'') {
        return Some(v.strip_suffix('\'')?.replace("''", "'"));
    }
    let Some(v) = v.strip_prefix('"') else { return Some(v.into()) };
    let mut out = String::new();
    let mut c = v.strip_suffix('"')?.chars();
    while let Some(x) = c.next() {
        if x != '\\' {
            out.push(x);
            continue;
        }
        let digits = match c.next()? {
            'x' => 2,
            'u' => 4,
            'U' => 8,
            x => {
                out.push(match x {
                    't' => '\t',
                    '_' => '\u{a0}',
                    'N' => '\u{85}',
                    'L' => '\u{2028}',
                    'P' => '\u{2029}',
                    x => x,
                });
                continue;
            }
        };
        let n = u32::from_str_radix(&c.by_ref().take(digits).collect::<String>(), 16).ok()?;
        out.push(char::from_u32(n)?);
    }
    Some(out)
}

/// The likeliest signs and how sure each is, from how likely each of `n` signs
/// is at each place. Repeats and "nothing" are left out.
pub fn likeliest(a: &[f32], n: usize) -> Vec<(usize, f32)> {
    let mut last = 0;
    let mut out: Vec<(usize, f32)> = Vec::new();
    for row in a.chunks_exact(n) {
        let top = row.iter().fold(f32::MIN, |a, b| a.max(*b));
        let best = row.iter().position(|v| *v == top).unwrap_or(0);
        if best != 0 {
            match out.last_mut() {
                // It is as sure as at its best place.
                Some(o) if best == last => o.1 = o.1.max(top),
                _ => out.push((best, top)),
            }
        }
        last = best;
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Left,
    /// From right to left.
    Right,
    Digit,
    Other,
}

fn kind(c: char) -> Kind {
    match c {
        '٠'..='٩' | '۰'..='۹' | '0'..='9' => Kind::Digit,
        '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}' if c.is_alphabetic() => Kind::Right,
        c if c.is_alphabetic() => Kind::Left,
        _ => Kind::Other,
    }
}

/// In the order it is read in, when some of it is from right to left.
fn from_right(mut line: Vec<char>) -> Vec<char> {
    let is = |c: char, k: Kind| kind(c) == k;
    let right = line.iter().filter(|c| is(**c, Kind::Right)).count();
    let left = line.iter().filter(|c| is(**c, Kind::Left)).count();
    if right >= left {
        line.reverse();
        line.iter_mut().for_each(|c| *c = other_side(*c));
        // Numbers and other words in it are the way they were.
        turn(&mut line, |c| is(c, Kind::Left) || is(c, Kind::Digit), |c| is(c, Kind::Right));
    } else {
        turn(&mut line, |c| is(c, Kind::Right), |c| is(c, Kind::Left) || is(c, Kind::Digit));
    }
    // Persian has its own form of two letters, which look the same in a word.
    if line.iter().any(|c| "پچژگ۴۵۶".contains(*c)) {
        for (a, b) in "يك٠١٢٣٧٨٩".chars().zip("یک۰۱۲۳۷۸۹".chars()) {
            line.iter_mut().filter(|c| **c == a).for_each(|c| *c = b);
        }
    }
    line
}

/// Turn around each part that begins and ends with an `inner` one and has no
/// `outer` one in it.
fn turn(line: &mut [char], inner: impl Fn(char) -> bool, outer: impl Fn(char) -> bool) {
    let mut i = 0;
    while i < line.len() {
        if !inner(line[i]) {
            i += 1;
            continue;
        }
        let end = line[i..].iter().position(|c| outer(*c)).map_or(line.len(), |n| i + n);
        let to = (i..end).rev().find(|j| inner(line[*j])).unwrap_or(i);
        line[i..=to].reverse();
        line[i..=to].iter_mut().for_each(|c| *c = other_side(*c));
        i = to + 1;
    }
}

fn other_side(c: char) -> char {
    const PAIRS: &str = "()[]{}<>«»";
    PAIRS.chars().position(|p| p == c).and_then(|i| PAIRS.chars().nth(i ^ 1)).unwrap_or(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(s: &str) -> String {
        let all = Signs(s.chars().map(String::from).collect());
        all.text(&(0..all.count()).map(|i| (i, 1.0)).collect::<Vec<_>>())
    }

    #[test]
    fn reads_the_list() {
        let s = Signs::read("PostProcess:\n  name: x\n  character_dict:\n  - '!'\n  - ''''\n  - \"\\u3000\"\n  - a\n  - \\\nOther: 1\n").unwrap();
        assert_eq!(s.0, ["", "!", "'", "\u{3000}", "a", "\\", " "]);
        assert!(Signs::read("nothing").is_none());
    }

    #[test]
    fn from_right_to_left() {
        // As they stand in a picture, from left to right.
        let back = |s: &str| s.chars().rev().collect::<String>();
        assert_eq!(seen(&back("שלום עולם")), "שלום עולם");
        assert_eq!(seen(&format!("{} 2024 {}", back("עולם"), back("שלום"))), "שלום 2024 עולם");
        assert_eq!(seen(&format!("(KDE) {}", back("من فضلك"))), "من فضلك (KDE)");
        assert_eq!(seen(&format!("Please say {} now", back("שלום עולם"))), "Please say שלום עולם now");
        assert_eq!(seen(&back("کتاب گل")), "کتاب گل");
        assert_eq!(seen(" left  as it is "), "left as it is");
    }

    #[test]
    fn repeats_are_one() {
        let row = |i: usize| (0..4).map(|k| if k == i { 0.9 } else { 0.03 }).collect::<Vec<f32>>();
        let a: Vec<f32> = [1, 1, 0, 1, 2, 0].into_iter().flat_map(row).collect();
        assert_eq!(likeliest(&a, 4), [(1, 0.9), (1, 0.9), (2, 0.9)]);
    }
}
