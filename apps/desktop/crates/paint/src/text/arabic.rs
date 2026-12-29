//! Joined letters and right-to-left order, for file names and copied text.

pub fn is_rtl(c: char) -> bool {
    matches!(c as u32, 0x590..=0x6ff | 0x750..=0x77f | 0xfb1d..=0xfdff | 0xfe70..=0xfefc)
}

/// The isolated form of each letter, and how many forms follow it: 2 joins
/// only to the right, 4 on both sides.
fn forms(c: char) -> Option<(u32, u8)> {
    Some(match c as u32 {
        0x621 => (0xfe80, 1),
        0x622 => (0xfe81, 2),
        0x623 => (0xfe83, 2),
        0x624 => (0xfe85, 2),
        0x625 => (0xfe87, 2),
        0x626 => (0xfe89, 4),
        0x627 => (0xfe8d, 2),
        0x628 => (0xfe8f, 4),
        0x629 => (0xfe93, 2),
        0x62a => (0xfe95, 4),
        0x62b => (0xfe99, 4),
        0x62c => (0xfe9d, 4),
        0x62d => (0xfea1, 4),
        0x62e => (0xfea5, 4),
        0x62f => (0xfea9, 2),
        0x630 => (0xfeab, 2),
        0x631 => (0xfead, 2),
        0x632 => (0xfeaf, 2),
        0x633 => (0xfeb1, 4),
        0x634 => (0xfeb5, 4),
        0x635 => (0xfeb9, 4),
        0x636 => (0xfebd, 4),
        0x637 => (0xfec1, 4),
        0x638 => (0xfec5, 4),
        0x639 => (0xfec9, 4),
        0x63a => (0xfecd, 4),
        0x641 => (0xfed1, 4),
        0x642 => (0xfed5, 4),
        0x643 => (0xfed9, 4),
        0x644 => (0xfedd, 4),
        0x645 => (0xfee1, 4),
        0x646 => (0xfee5, 4),
        0x647 => (0xfee9, 4),
        0x648 => (0xfeed, 2),
        0x649 => (0xfeef, 2),
        0x64a => (0xfef1, 4),
        0x67e => (0xfb56, 4),
        0x686 => (0xfb7a, 4),
        0x698 => (0xfb8a, 2),
        0x6a9 => (0xfb8e, 4),
        0x6af => (0xfb92, 4),
        0x6cc => (0xfbfc, 4),
        _ => return None,
    })
}

fn mark(c: char) -> bool {
    matches!(c as u32, 0x64b..=0x65f | 0x670)
}

/// Letters replaced by their joined shapes and put in visual order, with
/// the byte each came from.
pub fn shape(text: &str) -> (String, Vec<usize>) {
    let src: Vec<(usize, char)> = text.char_indices().collect();
    let mut out: Vec<(usize, char)> = Vec::with_capacity(src.len());
    let near = |i: usize, step: isize| -> Option<char> {
        let mut j = i as isize + step;
        while j >= 0 && (j as usize) < src.len() {
            let c = src[j as usize].1;
            if !mark(c) {
                return Some(c);
            }
            j += step;
        }
        None
    };
    let mut i = 0;
    while i < src.len() {
        let (b, c) = src[i];
        let joins_left = |c: Option<char>| c == Some('ـ') || c.and_then(forms).is_some_and(|f| f.1 == 4);
        let joins_right = |c: Option<char>| c == Some('ـ') || c.and_then(forms).is_some_and(|f| f.1 > 1);
        if let Some((base, n)) = forms(c) {
            let before = n > 1 && joins_left(near(i, -1));
            if c == 'ل' {
                let lam = match near(i, 1) {
                    Some('آ') => 0xfef5,
                    Some('أ') => 0xfef7,
                    Some('إ') => 0xfef9,
                    Some('ا') => 0xfefb,
                    _ => 0,
                };
                if lam != 0 && src.get(i + 1).is_some_and(|s| !mark(s.1)) {
                    out.push((b, char::from_u32(lam + before as u32).unwrap()));
                    i += 2;
                    continue;
                }
            }
            let after = n == 4 && joins_right(near(i, 1));
            let form = match (before, after) {
                (false, false) => 0,
                (true, false) => 1,
                (false, true) => 2,
                (true, true) => 3,
            };
            out.push((b, char::from_u32(base + form).unwrap()));
        } else {
            out.push((b, c));
        }
        i += 1;
    }
    // Order runs of each direction; the first letter sets the line's,
    // not a number, or a mark that says from right to left.
    let strong = |c: char| if (is_rtl(c) && !c.is_numeric()) || c == '\u{200f}' { Some(true) } else if c.is_alphanumeric() { Some(false) } else { None };
    let base = out.iter().filter(|c| !c.1.is_numeric()).find_map(|c| strong(c.1)).unwrap_or(false);
    let mut runs: Vec<(bool, Vec<(usize, char)>)> = Vec::new();
    let mut i = 0;
    while i < out.len() {
        let dir = strong(out[i].1).unwrap_or_else(|| {
            let next = out[i..].iter().find_map(|c| strong(c.1)).unwrap_or(base);
            let last = runs.last().map_or(base, |r| r.0);
            if next == last { last } else { base }
        });
        match runs.last_mut() {
            Some(r) if r.0 == dir => r.1.push(out[i]),
            _ => runs.push((dir, vec![out[i]])),
        }
        i += 1;
    }
    if base {
        runs.reverse();
    }
    let mut s = String::with_capacity(text.len());
    let mut bytes = Vec::with_capacity(out.len());
    for (rtl, mut r) in runs {
        if rtl {
            r.reverse();
        }
        for (b, c) in r {
            s.push(match c {
                '(' if rtl => ')',
                ')' if rtl => '(',
                '[' if rtl => ']',
                ']' if rtl => '[',
                c => c,
            });
            bytes.push(b);
        }
    }
    (s, bytes)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_number_does_not_turn_the_line() {
        let shown = |t: &str| super::shape(t).0;
        assert!(shown("3 سلام").ends_with(" 3") && shown("سلام 10:45").starts_with("10:45 "));
        assert!(shown("Zeph سلام").starts_with("Zeph ") && shown("\u{200f}Zeph سلام").ends_with(" Zeph\u{200f}"));
    }
}
