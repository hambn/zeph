//! Results of a web search, and what a page says, read without running
//! anything in it.

use crate::json::Json;
use crate::net::{fetch, plain, some};
use crate::web::{decode, encode};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub title: String,
    pub url: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub site: String,
    pub title: String,
    pub about: String,
    pub date: String,
    pub author: String,
    /// The address of its picture.
    pub picture: String,
    /// Headings, marked `true`, and paragraphs.
    pub text: Vec<(bool, String)>,
}

/// "https://www.example.com/a" is on "example.com".
pub fn site(url: &str) -> &str {
    let s = url.split_once("://").map_or(url, |x| x.1).split(['/', '?', '#']).next().unwrap_or("");
    s.strip_prefix("www.").unwrap_or(s)
}

/// Ask a search service. `since`: only pages from this many days.
pub fn search(service: &str, server: &str, q: &str, within: Option<&str>, since: Option<u32>) -> Result<Vec<Found>, String> {
    let q = within.map_or(q.to_string(), |s| format!("{q} site:{s}"));
    let v = match service {
        "Wikipedia" => read_wikipedia(&fetch(&format!("https://en.wikipedia.org/w/api.php?action=query&generator=search&gsrsearch={}&gsrlimit=20&prop=extracts%7Cinfo&exintro=1&exsentences=2&explaintext=1&exlimit=20&inprop=url&format=json&formatversion=2", encode(&q)))?),
        "SearXNG" => {
            if !server.starts_with("http") {
                return Err("Give the address of your SearXNG server in the settings first".into());
            }
            let time = since.map_or("", |d| if d <= 1 { "&time_range=day" } else if d <= 31 { "&time_range=month" } else { "&time_range=year" });
            read_searx(&fetch(&format!("{}/search?format=json&q={}{time}", server.trim_end_matches('/'), encode(&q)))?)
        }
        _ => {
            let time = since.map_or("", |d| if d <= 1 { "&df=d" } else if d <= 7 { "&df=w" } else if d <= 31 { "&df=m" } else { "&df=y" });
            let body = fetch(&format!("https://html.duckduckgo.com/html/?q={}{time}", encode(&q))).map_err(|e| if e.contains("(202)") { ASKS.into() } else { e })?;
            let v = read_duck(&body);
            if v.is_empty() && body.contains("anomaly") {
                return Err(ASKS.into());
            }
            v
        }
    };
    if v.is_empty() { Err("Nothing found".into()) } else { Ok(v) }
}

const ASKS: &str = "DuckDuckGo wants to see a person first. Search in the browser, or choose another source in the settings";

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(i) = rest.find(name) {
        let after = rest[i + name.len()..].trim_start();
        let own = i == 0 || rest.as_bytes()[i - 1].is_ascii_whitespace();
        rest = &rest[i + name.len()..];
        if let (true, Some(v)) = (own, after.strip_prefix('=')) {
            let v = v.trim_start();
            return Some(match v.chars().next()? {
                q @ ('"' | '\'') => v[1..].split(q).next()?,
                _ => v.split([' ', '>']).next()?,
            });
        }
    }
    None
}

fn read_duck(html: &str) -> Vec<Found> {
    let mut v: Vec<Found> = Vec::new();
    for part in html.split("class=\"result__title\"").skip(1) {
        let Some(a) = part.find("<a ").map(|i| &part[i..]) else { continue };
        let (Some(end), Some(link)) = (a.find("</a>"), attr(a, "href")) else { continue };
        let url = match link.split_once("uddg=") {
            Some((_, u)) => decode(u.split('&').next().unwrap_or("")),
            None => link.replace("&amp;", "&"),
        };
        // What is paid for goes through an address of their own.
        if !url.starts_with("http") || site(&url).ends_with("duckduckgo.com") || v.iter().any(|f| f.url == url) {
            continue;
        }
        let text = part.find("result__snippet").and_then(|i| part[i..].find('>').map(|j| &part[i + j + 1..])).map(|t| plain(t.split("</a>").next().unwrap_or(""))).unwrap_or_default();
        v.push(Found { title: plain(&a[a.find('>').map_or(0, |i| i + 1)..end]), url, text });
    }
    v
}

fn read_wikipedia(body: &str) -> Vec<Found> {
    let Some(j) = Json::read(body) else { return Vec::new() };
    let mut v: Vec<&Json> = j.get("query").get("pages").list().iter().collect();
    v.sort_by(|a, b| a.get("index").num().unwrap_or(99.0).total_cmp(&b.get("index").num().unwrap_or(99.0)));
    v.into_iter().map(|p| Found { title: p.get("title").str().into(), url: p.get("fullurl").str().into(), text: p.get("extract").str().split_whitespace().collect::<Vec<_>>().join(" ") }).filter(|f| !f.url.is_empty()).collect()
}

fn read_searx(body: &str) -> Vec<Found> {
    let Some(j) = Json::read(body) else { return Vec::new() };
    j.get("results").list().iter().take(30).map(|p| Found { title: p.get("title").str().into(), url: p.get("url").str().into(), text: plain(p.get("content").str()) }).filter(|f| f.url.starts_with("http")).collect()
}

/// Read a page: its first megabyte and a half at most.
pub fn page(url: &str) -> Result<Page, String> {
    let b = some(&url.replacen("http://", "https://", 1), 1_500_000)?;
    let start = String::from_utf8_lossy(&b[..b.len().min(2048)]).to_lowercase();
    if !start.contains("<html") && !start.contains("<!doctype html") && !start.contains("<head") {
        return Err("This is a file, not a page".into());
    }
    let old = ["charset=iso-8859-1", "charset=\"iso-8859-1", "charset=windows-1252", "charset=\"windows-1252"].iter().any(|c| start.contains(c));
    let t = if old { b.iter().map(|c| *c as char).collect() } else { String::from_utf8_lossy(&b).into_owned() };
    let mut p = read_page(&t);
    if p.site.is_empty() {
        p.site = site(url).into();
    }
    p.picture = whole(url, &p.picture);
    Ok(p)
}

/// An address as seen from a page.
fn whole(page: &str, link: &str) -> String {
    let link = link.replace("&amp;", "&");
    let host = page.split_once("://").map_or("", |x| x.1).split('/').next().unwrap_or("");
    match () {
        _ if link.starts_with("https://") => link,
        _ if link.starts_with("http://") => link.replacen("http", "https", 1),
        _ if link.starts_with("//") => format!("https:{link}"),
        _ if link.starts_with('/') => format!("https://{host}{link}"),
        _ => String::new(),
    }
}

/// Parts of a page that are never its text.
const SKIP: &[&str] = &["script", "style", "noscript", "svg", "nav", "header", "footer", "aside", "form", "template", "figure", "button", "select", "iframe", "table"];

fn read_page(html: &str) -> Page {
    let mut p = Page::default();
    // Within these bounds, everything is copied as it is, so that both can be
    // searched with the same positions.
    let low = html.to_ascii_lowercase();
    for (i, _) in low.match_indices("<meta") {
        let tag = &html[i..i + low[i..].find('>').unwrap_or(0)];
        let Some(k) = attr(tag, "property").or_else(|| attr(tag, "name")) else { continue };
        let v = plain(attr(tag, "content").unwrap_or(""));
        let to = match k.to_ascii_lowercase().as_str() {
            "og:title" => &mut p.title,
            "og:description" | "description" => &mut p.about,
            "og:site_name" => &mut p.site,
            "og:image" | "twitter:image" => &mut p.picture,
            "article:published_time" | "date" | "dc.date" => &mut p.date,
            "author" => &mut p.author,
            _ => continue,
        };
        if to.is_empty() {
            *to = v;
        }
    }
    p.date.truncate(p.date.char_indices().nth(10).map_or(p.date.len(), |c| c.0));
    if p.author.starts_with("http") {
        p.author.clear();
    }
    if let (true, Some(i)) = (p.title.is_empty(), low.find("<title")) {
        let t = &html[i..];
        p.title = plain(t.find('>').map_or("", |j| t[j + 1..].split("</").next().unwrap_or("")));
    }
    // The article if the page names one, or all of it.
    let from = ["<article", "<main", "<body"].iter().find_map(|t| low.find(t)).unwrap_or(0);
    let mut at = from;
    let mut size = 0;
    while let Some(i) = low[at..].find('<').map(|i| i + at) {
        let name: &str = low[i + 1..].split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("");
        if let Some(s) = SKIP.iter().find(|s| **s == name) {
            at = low[i..].find(&format!("</{s}")).map_or(low.len(), |e| i + e + 2);
            continue;
        }
        if !matches!(name, "p" | "h2" | "h3" | "li") {
            at = i + 1;
            continue;
        }
        let Some(start) = low[i..].find('>').map(|e| i + e + 1) else { break };
        let end = low[start..].find(&format!("</{name}")).map_or(low.len(), |e| start + e);
        at = if name == "li" { start } else { end };
        // Some pages never close them.
        let end = end.min(start + low[start..].find(&format!("<{name}")).filter(|e| *e > 0).unwrap_or(usize::MAX - start));
        let t = plain(&html[start..end.max(start)]);
        let head = name.starts_with('h');
        let n = t.chars().count();
        if (head && (3..90).contains(&n)) || (!head && n >= if name == "li" { 80 } else { 50 }) {
            if name == "li" && html[start..end].contains("<p") {
                continue;
            }
            size += n;
            p.text.push((head, t.trim_matches(['§', '¶', '#', ' ']).to_string()));
            if size > 4000 || p.text.len() > 30 {
                break;
            }
        }
    }
    while p.text.last().is_some_and(|t| t.0) {
        p.text.pop();
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_results() {
        let v = read_duck(r#"<h2 class="result__title"><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fa.org%2Fx%2Dy&amp;rut=1">A <b>b</b></a></h2><a class="result__snippet" href="z">One &amp; two</a>
            <h2 class="result__title"><a href="https://duckduckgo.com/y.js?ad=1">Ad</a></h2>"#);
        assert_eq!(v, [Found { title: "A b".into(), url: "https://a.org/x-y".into(), text: "One & two".into() }]);
        assert_eq!((site("https://www.a.org/x"), site("https://b.org?x")), ("a.org", "b.org"));
    }

    #[test]
    fn reads_pages() {
        let long = "word ".repeat(20);
        let p = read_page(&format!(r#"<html><head><title>T &amp; U</title><meta property="og:image" content="/a.png"><meta name="description" content="About it"></head><body><nav><p>{long}</p></nav><article><h2>First</h2><script>var p="<p>{long}</p>"</script><p>{long}É</p><p>short</p><h2>Last</h2></article>"#));
        assert_eq!((p.title.as_str(), p.about.as_str(), p.picture.as_str()), ("T & U", "About it", "/a.png"));
        assert_eq!(p.text.len(), 2);
        assert!(p.text[0].0 && p.text[1].1.ends_with("word É"));
        assert_eq!(whole("https://a.org/b/c", "/a.png"), "https://a.org/a.png");
        // Broken pages must not take the launcher down.
        for t in ["<", "<p", "<p>", "<meta", "<article><p>x", "</p><li>", "<title>é", "<h2>İ<p>"] {
            read_page(t);
        }
    }
}
