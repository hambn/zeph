use crate::item::{Act, Art, Details, Mode, action};
use crate::launcher::App;
use crate::launcher::filters::Filter;
use crate::prefs;
use crate::tools::web::list::web_url;
use crate::ui::doc::Block;
use crate::ui::glyphs::Glyph;
use engine::web::{self, Finds};
use host::Clip;
use std::rc::Rc;

/// A search on one of the sites.
pub fn details(a: &App, engine: usize, q: &str, d: &mut Details) {
    let e = &web::ENGINES[engine];
    let u = web_url(a, engine, q);
    d.title = if q.is_empty() { e.name.into() } else { q.to_string() };
    d.about = if q.is_empty() { String::new() } else { format!("on {}", e.name) };
    d.facts.push(("Shortcut".into(), format!("{} words", e.keys[0])));
    d.acts.push(action(Glyph::Open, "Search in browser", "Enter", Act::Url(u.clone())));
    if let Some(t) = here(a, engine, q) {
        d.acts.push(action(Glyph::Search, "Show results here", "Tab", Act::Fetch(Mode::Web, t)));
    }
    d.acts.push(action(Glyph::Copy, "Copy link", "Ctrl+C", Act::Copy(Clip::Text(u))));
}

/// A typed address.
pub fn address(u: &str, d: &mut Details) {
    d.about = u.to_string();
    d.acts.push(action(Glyph::Open, "Open in browser", "Enter", Act::Url(u.to_string())));
    d.acts.push(action(Glyph::Copy, "Copy link", "Ctrl+C", Act::Copy(Clip::Text(u.to_string()))));
}

/// What to type in Web to get the results of this engine in the list.
pub fn here(a: &App, engine: usize, q: &str) -> Option<String> {
    if q.is_empty() || prefs::get(&a.world.set, "web.results") == "Off" {
        return None;
    }
    let e = &web::ENGINES[engine];
    match e.finds {
        Finds::Pages(_) => Some(q.to_string()),
        Finds::Its => Some(format!("{} {q}", e.keys[0])),
        Finds::Answer => None,
    }
}

/// A page found on the web, as far as it could be read.
pub fn page(a: &App, f: &engine::pages::Found, d: &mut Details) {
    let site = engine::pages::site(&f.url).trim_start_matches("www.").to_string();
    let mut v = Vec::new();
    let read = a.tools.web.pages.iter().find(|p| p.0 == f.url).map(|p| &p.1);
    if let Some(Ok(p)) = read {
        if !p.picture.is_empty() {
            v.push(Block::Picture(p.picture.clone()));
        }
        v.push(Block::Title(if p.title.is_empty() { f.title.clone() } else { p.title.clone() }, None));
        let site = if p.site.is_empty() { site } else { p.site.clone() };
        v.push(Block::Note([&site, &p.date, &p.author].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("  ·  ")));
        if p.text.is_empty() {
            v.push(Block::Text(if p.about.is_empty() { f.text.clone() } else { p.about.clone() }));
        }
        v.extend(p.text.iter().map(|(head, t)| if *head { Block::Head(t.clone()) } else { Block::Text(t.clone()) }));
    } else {
        v.push(Block::Title(f.title.clone(), None));
        v.push(Block::Note(site));
        v.push(Block::Text(f.text.clone()));
        match read {
            Some(Err(e)) => v.push(Block::Note(e.clone())),
            _ if prefs::on(&a.world.set, "web.preview") => v.push(Block::Note("Reading the page…".into())),
            _ => {}
        }
    }
    d.art = Art::Doc(Rc::new(v));
    d.acts.push(action(Glyph::Open, "Open in browser", "Enter", Act::Url(f.url.clone())));
    d.acts.push(action(Glyph::Copy, "Copy link", "Ctrl+C", Act::Copy(Clip::Text(f.url.clone()))));
    d.acts.push(action(Glyph::Filter, "Only from this site", "", Act::Filter(Filter::Site(engine::pages::site(&f.url).trim_start_matches("www.").into()))));
}
