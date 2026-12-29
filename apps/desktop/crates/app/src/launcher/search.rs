//! What the first page finds for what is typed.

use crate::extensions::list::{extended, extension_row};
use crate::tools::apps::list::found_apps;
use crate::tools::colours::list::colors_named;
use crate::tools::files::list::{DETAILS, INSIDE, by_details, inside, walked};
use crate::tools::library::list::kept_row;
use crate::tools::session::list::power_rows;
use crate::tools::system::list::panels;
use crate::tools::web::list::{address_row, desktops_own, preferred, web_row};
use crate::tools::windows::list::windows;
use crate::{tools, prefs};
use crate::item::{About, Act, Icon, Mode, Row, What, action};
use crate::launcher::App;
use crate::launcher::rows::{List, file_row, flat, place_row, row};
use crate::ui::glyphs::Glyph;
use engine::search::{fold, score, to_latin};
use engine::web;
use paint::canvas::Color;

/// Results of one kind, under a heading. How well the best one fits decides
/// whether a kind may go before the ones it usually follows.
struct Group {
    name: &'static str,
    best: f32,
    rows: Vec<Row>,
}

impl Group {
    /// The best of these, at most so many.
    fn of(name: &'static str, mut v: Vec<(f32, Row)>, most: usize) -> Group {
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        Group { name, best: v.first().map_or(0.0, |r| r.0), rows: v.into_iter().take(most).map(|r| r.1).collect() }
    }

    /// One that stays below the others, however well it fits.
    fn last(name: &'static str, rows: Vec<Row>) -> Group {
        Group { name, best: 0.0, rows }
    }
}

fn mode_row(m: &About) -> Row {
    row(format!("mode:{}", m.name), Icon::Line(m.glyph, m.color), m.name, m.what, What::Mode(m.mode))
}

/// "$ htop": this line, and those that ran before.
fn commands(a: &App, line: &str) -> Vec<Row> {
    let row = |l: &str, note: &str| {
        let acts = vec![
            action(Glyph::Terminal, "Run in a terminal", "Enter", Act::Shell(l.into(), true)),
            action(Glyph::Bolt, "Run without a window", "Ctrl+Enter", Act::Shell(l.into(), false)),
            action(Glyph::Copy, "Copy", "Ctrl+C", Act::Copy(host::Clip::Text(l.into()))),
        ];
        row(format!("run:{l}"), Icon::Line(Glyph::Terminal, Color::rgb(0x4ade80)), l, note, What::Idea(acts))
    };
    let mut v = Vec::new();
    if !line.is_empty() {
        v.push(row(line, "Run in your terminal"));
    }
    let mut old: Vec<&str> = a.world.usage.keys("run:").map(|k| k.trim_start_matches("run:")).filter(|l| *l != line && l.contains(line)).collect();
    old.sort_by_key(|l| std::cmp::Reverse(a.world.usage.last(&format!("run:{l}"))));
    v.extend(old.into_iter().take(20).map(|l| row(l, "Ran before")));
    v
}

/// Pages of the settings that go by this name.
fn settings(a: &App, q: &str) -> Vec<(f32, Row)> {
    const PAGES: &[(&str, &str, &str, &str)] = &[
        ("", "Zeph settings", "settings preferences options configure customize", "Tools, shortcuts, sources and the look"),
        ("look", "Zeph theme", "theme look appearance accent dark glass transparency animations", "Glass, accent colour and movement"),
        ("extensions", "Zeph extensions", "extensions plugins addons", "Add, write and remove them"),
        ("update", "Update Zeph", "update upgrade version", "Newer versions, and how they come"),
        ("about", "About Zeph", "about version license", "This version, and what it sends"),
    ];
    let own = a.world.apps.iter().any(|p| p.id.starts_with("zeph-settings"));
    PAGES
        .iter()
        .filter(|p| !own || !p.0.is_empty())
        .map(|(page, name, words, about)| {
            let s = if words.split(' ').any(|w| w.starts_with(q)) { 62.0 } else { score(q, &fold(name)) - 2.0 };
            let open = action(Glyph::Gear, "Open", "Enter", Act::Settings(page.to_string()));
            (s, row(format!("settings:{page}"), Icon::Line(Glyph::Gear, Color::rgb(0x9aa4b2)), *name, *about, What::Idea(vec![open])))
        })
        .collect()
}

/// The applications, by the letters of another keyboard if those say more.
fn applications(a: &App, text: &str, q: &str) -> Vec<(f32, Row)> {
    let mut apps = found_apps(a, q);
    // The keyboard may still be in another language.
    if apps.first().is_none_or(|b| b.0 < 60.0)
        && let Some(l) = to_latin(text) {
            let other = found_apps(a, &fold(&l));
            if other.first().is_some_and(|b| b.0 >= 60.0) {
                apps = other;
            }
        }
    let best = apps.first().map_or(0.0, |b| b.0);
    apps.retain(|r| r.0 >= if best > 75.0 { 54.0 } else { 40.0 });
    apps
}

/// How well what is typed begins one of these words.
fn worded(words: &str, q: &str) -> f32 {
    if q.len() > 2 && words.split(' ').any(|w| w.starts_with(q)) { 66.0 } else { 0.0 }
}

/// What belongs to Zeph: extensions, kept words, tools and settings.
fn own(a: &App, q: &str) -> Vec<(f32, Row)> {
    let mut v: Vec<(f32, Row)> = Vec::new();
    v.extend(a.extensions.on.iter().map(|e| {
        let row = extension_row(e, e.about.clone(), What::Try(Mode::Home, format!("{} ", e.keyword)));
        (score(q, &fold(&e.name)).max(score(q, &e.keyword)), row)
    }));
    v.extend(a.tools.library.kept.iter().filter(|k| k.word != q).map(|k| (score(q, &k.word), kept_row(k, ""))));
    v.extend(a.world.modes.iter().map(|m| (score(q, &fold(m.name)).max(worded(m.words, q)) - 1.0, mode_row(m))));
    if q.len() > 2 {
        v.extend(settings(a, q));
    }
    v
}

/// What answers the words themselves, which needs no heading.
fn direct(a: &App, text: &str) -> Vec<Row> {
    let mut out = Vec::new();
    let (word, rest) = text.split_once(' ').unwrap_or((text, ""));
    if let Some(k) = a.kept(word).filter(|k| rest.is_empty() || k.asks()) {
        out.push(kept_row(k, rest.trim()));
    }
    if a.world.has(Mode::Web) {
        out.extend(web::prefixed(text).filter(|(_, rest, colon)| *colon || !rest.is_empty()).map(|(e, rest, _)| web_row(e, rest)));
        out.extend(desktops_own(a, text));
    }
    out.extend(web::address(text).map(address_row));
    out
}

/// Everything, applications first, then places, then the rest.
pub fn all(a: &App, text: &str) -> List {
    if let Some((e, rest)) = a.extension(&a.field.text) {
        return flat(extended(a, e, rest));
    }
    if let Some(line) = text.strip_prefix('$').filter(|_| prefs::on(&a.world.set, "home.commands")) {
        return flat(commands(a, line.trim()));
    }
    let mut out = direct(a, text);
    if let Some(v) = walked(text) {
        out.extend(v);
        return flat(out);
    }
    let mut answers = Vec::new();
    tools::ALL.iter().for_each(|f| f.answer(a, text, &mut answers));
    out.extend(answers);

    let q = fold(text);
    let fits = |v: Vec<(f32, Row)>| v.into_iter().filter(|r| r.0 >= 54.0).collect::<Vec<_>>();
    let mut apps = applications(a, text, &q);
    let panels = if a.world.has(Mode::System) && prefs::on(&a.world.set, "system.home") { panels(a, &q) } else { Vec::new() };
    // The settings program lists some of its pages as actions of its own.
    apps.retain(|r| !matches!(r.1.what, What::AppAction(..)) || !panels.iter().any(|p| p.1.title == r.1.title));
    let places = a.tools.files.places.iter().map(|p| (score(&q, &fold(&p.name)), place_row(p))).collect();
    let power = power_rows(a).filter(|_| a.world.has(Mode::Session)).map(|(p, r)| (score(&q, &fold(p.name)).max(worded(p.words, &q)), r)).collect();
    let mut groups = vec![
        Group::of("Applications", apps, 7),
        Group::of("System Settings", panels, 5),
        Group::of("Places", fits(places), 4),
        Group::of("Zeph", fits(own(a, &q)), 5),
        Group::of("Session", fits(power), 4),
    ];
    // Weak matches of one kind do not push down what was clearly meant.
    groups.sort_by_key(|g| match g.best {
        b if b >= 94.0 => 0,
        b if b >= 76.0 => 1,
        b if b >= 58.0 => 2,
        _ => 3,
    });
    let known = |p: &str| a.tools.files.places.iter().any(|x| x.path.trim_end_matches('/') == p);
    let files = a.tools.files.found.files.iter().filter(|i| !known(&i.path)).filter(|i| a.tools.files.found_for == text || score(&q, &fold(&i.name)) > 45.0);
    groups.push(Group::last("Files", files.take(9).cloned().map(file_row).collect()));
    groups.push(Group::last(DETAILS, by_details(a, text).into_iter().take(5).collect()));
    if q.len() > 2 && a.world.has(Mode::Windows) && prefs::on(&a.world.set, "windows.home") {
        groups.push(Group::of("Windows", windows(a, text).into_iter().filter(|r| r.0 >= 60.0).collect(), 3));
    }
    groups.push(Group::last("Colours", colors_named(text).filter(|_| a.world.has(Mode::Colors)).into_iter().collect()));
    if a.world.has(Mode::Web) && !out.iter().any(|r| matches!(r.what, What::Web { .. })) {
        groups.push(Group::last("Web", vec![web_row(preferred(a), text)]));
    }
    // Below all others: these come late, and must not take the place of one
    // that is about to be opened.
    groups.push(Group::last(INSIDE, inside(a, text)));
    let mut heads = Vec::new();
    for g in groups.into_iter().filter(|g| !g.rows.is_empty()) {
        heads.push((out.len(), g.name.to_string()));
        out.extend(g.rows);
    }
    (out, heads)
}
