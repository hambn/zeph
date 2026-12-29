use crate::item::{Icon, Mode, Row, What};
use crate::launcher::App;
use crate::launcher::filters::{self, Filter};
use crate::launcher::rows::{List, row};
use crate::prefs;
use crate::ui::glyphs::Glyph;
use engine::{time, web};
use paint::canvas::Color;

pub fn web_row(engine: usize, q: &str) -> Row {
    let e = &web::ENGINES[engine];
    let title = if q.is_empty() { format!("Open {}", e.name) } else { format!("Search {} for “{q}”", e.name) };
    row(format!("web:{}", e.name), Icon::Line(Glyph::Globe, Color::rgb(e.color)), title, "", What::Web { engine, q: q.into() })
}

/// “imdb:matrix”, for a site we don't have and the desktop does.
pub fn desktops_own(a: &App, text: &str) -> Option<Row> {
    if web::prefixed(text).is_some() {
        return None;
    }
    let (site, q) = a.tools.web.site(text)?;
    let title = if q.is_empty() { format!("Open {}", site.name) } else { format!("Search {} for “{q}”", site.name) };
    Some(row("", Icon::Line(Glyph::Globe, Color::rgb(0x60a5fa)), title, "", What::Address(web::with(&site.url, q))))
}

/// The search site used most, or the one that was chosen.
pub fn preferred(a: &App) -> usize {
    if let Some(i) = web::ENGINES.iter().position(|e| e.name == prefs::get(&a.world.set, "web.engine")) {
        return i;
    }
    let now = time::now();
    let used = |i: &usize| a.world.usage.boost(&format!("web:{}", web::ENGINES[*i].name), now);
    (0..web::ENGINES.len()).filter(|i| web::ENGINES[*i].everywhere()).max_by(|x, y| used(x).total_cmp(&used(y)).then(y.cmp(x))).unwrap_or(0)
}

/// “yt lofi” asks one site; a search engine's own word asks for nothing special.
pub fn asked(text: &str) -> (Option<&'static web::Engine>, &str) {
    match web::prefixed(text) {
        Some((e, rest, _)) => (Some(&web::ENGINES[e]).filter(|e| !e.everywhere()), rest),
        None => (None, text.trim()),
    }
}

/// Where to look for this, with the filters said the way each engine wants.
pub fn web_url(a: &App, engine: usize, q: &str) -> String {
    let e = &web::ENGINES[engine];
    let site = a.filters.iter().find_map(|f| if let Filter::Site(s) = f { Some(s.as_str()) } else { None });
    if !e.everywhere() || q.is_empty() || a.mode != Mode::Web {
        return e.address(q);
    }
    let u = e.address(&site.map_or(q.to_string(), |s| format!("{q} site:{s}")));
    u + &filters::days(a).and_then(|d| e.since(d)).unwrap_or_default()
}

pub fn found_row(f: &engine::pages::Found) -> Row {
    let site = engine::pages::site(&f.url).trim_start_matches("www.");
    row(format!("found:{}", f.url), Icon::Line(Glyph::Globe, Color::rgb(0x60a5fa)), f.title.clone(), site, What::Found(f.clone()))
}

pub fn websites(a: &App, text: &str) -> List {
    let engines = engines(a, text);
    match &a.tools.web.results {
        Some((t, f, v)) if !text.is_empty() && t.trim() == text && *f == a.filters => {
            let mut rows: Vec<Row> = v.iter().map(found_row).collect();
            let heads = vec![(rows.len(), "In the browser".to_string())];
            rows.extend(engines);
            (rows, heads)
        }
        _ => (engines, Vec::new()),
    }
}

pub fn engines(a: &App, text: &str) -> Vec<Row> {
    // “yt lofi” asks for YouTube first; the others then look for the rest.
    let (first, q) = match web::prefixed(text) {
        Some((e, rest, _)) => (e, rest),
        None => (preferred(a), text),
    };
    let mut out = Vec::from_iter(desktops_own(a, text));
    out.push(web_row(first, q));
    out.extend((0..web::ENGINES.len()).filter(|i| *i != first && !prefs::list(&a.world.set, "web.off").contains(&web::ENGINES[*i].name)).map(|i| web_row(i, q)));
    for r in &mut out {
        if let What::Web { engine, .. } = r.what {
            r.side = web::ENGINES[engine].keys[0].into();
        }
    }
    out
}

/// An address, typed or pasted.
pub fn address_row(u: String) -> Row {
    row("", Icon::Line(Glyph::Link, Color::rgb(0x60a5fa)), u.trim_start_matches("https://"), "Open in your browser", What::Address(u.clone()))
}
