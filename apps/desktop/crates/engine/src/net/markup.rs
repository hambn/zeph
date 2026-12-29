//! Text without its markup.

/// The character that a text beginning with & stands for, and how much of it.
fn entity(t: &str) -> (char, usize) {
    let Some(e) = t.find(';').filter(|e| *e < 10) else { return ('&', 1) };
    let c = match &t[1..e] {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        n => n.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32),
    };
    c.map_or(('&', 1), |c| (c, e + 1))
}

/// A text with its entities read, and everything else as it is.
pub fn unescape(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = rest.find('&') {
        let (c, len) = entity(&rest[i..]);
        out.push_str(&rest[..i]);
        out.push(c);
        rest = &rest[i + len..];
    }
    out + rest
}

/// Text without its markup.
pub fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find(['<', '&']) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if rest.starts_with('<') {
            // Style sheets come along inside some entries.
            let end = if rest.starts_with("<style") { rest.find("</style>").map(|e| e + 7) } else { rest.find('>') };
            match end {
                Some(e) => rest = &rest[e + 1..],
                None => return out,
            }
        } else {
            let (c, len) = entity(rest);
            out.push(c);
            rest = &rest[len..];
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leaves_only_words() {
        assert_eq!(plain("<a href=\"x>\">The</a> &amp; <i>way</i>&nbsp;it&#39;s"), "\">The & way it's");
        assert_eq!(unescape("a < b &amp;&nbsp;c\n&d; <i>&#39;"), "a < b & c\n&d; <i>'");
    }
}
