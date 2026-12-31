//! The panel beside the list: what the selected thing is, and what it can do.

use crate::tools::{self, apps, clipboard, colours, convert, dictionary, emoji, files, library, maths, playing, session, system, translate, web, windows};
use crate::{help, prefs};
use crate::item::*;
use crate::launcher::{App, home};
use crate::ui::glyphs::Glyph;
use std::rc::Rc;

pub fn of(a: &mut App, r: &Row) -> Details {
    if a.about_picks() {
        return files::panel::many(a);
    }
    let mut d = about(a, r);
    if matches!(r.what, What::App(_) | What::Panel(_) | What::File(_)) {
        let name = home::name(r);
        for (key, glyph, add, drop) in [("home.first", Glyph::Star, "Always first on the first page", "No longer first on the first page"), ("home.never", Glyph::Close, "Never on the first page", "Allow it on the first page again")] {
            let there = prefs::list(&a.world.set, key).iter().any(|n| n.eq_ignore_ascii_case(&name));
            d.acts.push(action(glyph, if there { drop } else { add }, "", Act::Listed(key, name.clone(), !there)));
        }
    }
    d
}

/// What the tools say about it.
fn about(a: &mut App, r: &Row) -> Details {
    let mut d = Details { art: Art::Icon(r.icon.clone()), title: r.title.clone(), about: String::new(), facts: Vec::new(), tags: Vec::new(), acts: Vec::new() };
    match &r.what {
        What::App(i) => apps::panel::details(a, *i, r, &mut d),
        What::Panel(i) => system::panel::details(a, *i, &mut d),
        What::AppAction(i, j) => apps::panel::action_details(a, *i, *j, r, &mut d),
        What::File(i) => files::panel::details(a, i, r, &mut d),
        What::Kept(word, words) => library::panel::details(a, word, words, &mut d),
        What::Idea(acts) => {
            d.about = r.note.clone();
            d.acts = acts.clone();
        }
        What::Mode(m) => {
            let m = m.about().unwrap();
            if a.mode == Mode::Help {
                d.art = Art::Doc(Rc::new(help::page(&a.world.set, a.world.has(m.mode), m.mode)));
            }
            d.about = m.what.into();
            d.facts.push(("Shortcut".into(), format!("Ctrl+{}", m.key.to_ascii_uppercase())));
            d.acts.push(action(m.glyph, format!("Open {}", m.name), "Enter", Act::Enter(m.mode)));
            if a.mode != Mode::Help {
                d.acts.extend(help::link(m.mode));
            }
            d.acts.extend(help::settings(m.mode));
        }
        What::Web { engine, q } => web::panel::details(a, *engine, q, &mut d),
        What::Address(u) => web::panel::address(u, &mut d),
        What::Answer(x) => maths::panel::answer(a, x, r, &mut d),
        What::Clock(k) => convert::panel::details(a, k, &mut d),
        What::Graph(q) => maths::panel::graph(a, q, &mut d),
        What::Clip(id) => clipboard::panel::details(a, *id, &mut d),
        What::Window(w) => windows::panel::details(w, r, &mut d),
        What::Player(i) => playing::panel::details(a, *i, &mut d),
        What::Session(s) => session::panel::details(*s, &mut d),
        What::Color(c) => colours::panel::details(a, *c, &mut d),
        What::Pick => colours::panel::pick(&mut d),
        What::Emoji(i) => emoji::panel::details(a, *i, &mut d),
        What::Translate(from, to, text) => translate::panel::details(a, *from, to, text, &mut d),
        What::Word(w) => dictionary::panel::details(a, w, &mut d),
        What::Found(f) => web::panel::page(a, f, &mut d),
        What::Ask(m, text) => {
            d.about = r.note.clone();
            if let Some(f) = tools::of(*m) {
                f.ask(*m, text, &mut d);
            }
        }
        What::Try(m, text) => {
            d.about = r.note.clone();
            // Show at once what it leads to.
            let shown = tools::of(*m).and_then(|f| f.preview(a, *m, text, &mut d));
            if let Some(x) = shown {
                d.art = Art::Big(x.result);
                d.facts = x.forms.into_iter().take(5).collect();
            }
            d.acts.push(action(Glyph::Right, "Try it", "Enter", Act::Type(*m, text.clone())));
        }
        What::Process(name, ids, size) => system::panel::process(name, ids, *size, &mut d),
        What::Brightness(v) => {
            d.about = r.note.clone();
            d.acts.push(action(Glyph::Sun, "Set", "Enter", Act::Brightness(*v)));
        }
        What::Help(keys, more) => {
            d.art = Art::Doc(Rc::new(help::key(&r.title, keys, more)));
        }
    }
    d
}

