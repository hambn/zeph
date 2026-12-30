//! Reading the elements of a file.

use super::value::length;

#[derive(Debug, Default)]
pub(super) struct Node {
    pub(super) name: String,
    pub(super) attrs: Vec<(String, String)>,
    pub(super) kids: Vec<Node>,
    pub(super) text: String,
}

impl Node {
    pub(super) fn get(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == k).map(|a| a.1.as_str())
    }

    pub(super) fn num(&self, k: &str, whole: f32) -> f32 {
        self.get(k).map_or(0.0, |v| length(v, whole))
    }
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

pub(super) fn parse(src: &str) -> Option<Node> {
    let b = src.as_bytes();
    let mut stack = vec![Node::default()];
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'<' {
            let e = src[i..].find('<').map_or(b.len(), |e| i + e);
            let t = src[i..e].trim();
            if !t.is_empty() {
                stack.last_mut()?.text.push_str(t);
            }
            i = e;
            continue;
        }
        let rest = &src[i..];
        let past = |end: &str| rest.find(end).map_or(b.len(), |e| i + e + end.len());
        if rest.starts_with("<!--") {
            i = past("-->");
        } else if rest.starts_with("<![CDATA[") {
            let e = past("]]>");
            stack.last_mut()?.text.push_str(src.get(i + 9..e.saturating_sub(3)).unwrap_or(""));
            i = e;
        } else if rest.starts_with("<!") {
            // A DOCTYPE may carry a block in square brackets.
            let close = rest.find('>').unwrap_or(rest.len());
            i = if rest[..close].contains('[') { past("]>") } else { past(">") };
        } else if rest.starts_with("<?") {
            i = past("?>");
        } else if rest.starts_with("</") {
            i = past(">");
            if stack.len() > 1 {
                let n = stack.pop()?;
                stack.last_mut()?.kids.push(n);
            }
        } else {
            i += 1;
            let s = i;
            while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
                i += 1;
            }
            let mut n = Node { name: src[s..i].rsplit(':').next()?.to_string(), ..Default::default() };
            loop {
                while i < b.len() && b[i].is_ascii_whitespace() {
                    i += 1;
                }
                match b.get(i)? {
                    b'>' => {
                        i += 1;
                        stack.push(n);
                        if stack.len() > 200 {
                            return None;
                        }
                        break;
                    }
                    b'/' if b.get(i + 1) != Some(&b'>') => i += 1,
                    b'/' => {
                        i += 2;
                        stack.last_mut()?.kids.push(n);
                        break;
                    }
                    _ => {
                        let s = i;
                        while i < b.len() && b[i] != b'=' && b[i] != b'>' {
                            i += 1;
                        }
                        let key = src[s..i].trim();
                        i += 1;
                        while i < b.len() && b[i].is_ascii_whitespace() {
                            i += 1;
                        }
                        let q = *b.get(i).filter(|q| matches!(q, b'"' | b'\''))?;
                        let e = i + 1 + src.get(i + 1..)?.find(q as char)?;
                        let key = if key == "xlink:href" { "href" } else { key };
                        n.attrs.push((key.to_string(), unescape(&src[i + 1..e])));
                        i = e + 1;
                    }
                }
            }
        }
    }
    while stack.len() > 1 {
        let n = stack.pop()?;
        stack.last_mut()?.kids.push(n);
    }
    stack.pop()
}
