use crate::item::{Act, Icon, Mode, Row, What, action};
use crate::launcher::App;
use crate::ui::glyphs::Glyph;
use engine::extend::{Extension, Then};

pub fn extension_row(e: &Extension, note: String, what: What) -> Row {
    let icon = Icon::Theme(vec![e.picture(), "application-x-addon".into(), "applications-utilities".into()]);
    Row { id: format!("ext:{}", e.id), icon, title: e.name.clone(), note, side: e.keyword.clone(), what }
}

/// What an extension lists for the text after its keyword.
pub fn extended(a: &App, e: &Extension, q: &str) -> Vec<Row> {
    let said = a.features.extensions.listed.as_ref().filter(|l| l.0 == e.id);
    let (note, lines) = match said {
        _ if q.is_empty() && !e.eager => (e.about.clone(), None),
        None => ("Asking…".into(), None),
        Some((_, for_, Err(why))) => (if for_ == q { why.clone() } else { "Asking…".into() }, None),
        Some((_, for_, Ok(v))) if v.is_empty() => (if for_ == q { "It has nothing to say about that".into() } else { "Asking…".into() }, None),
        // The last answer stays until the next one is here.
        Some((.., Ok(v))) => (String::new(), Some(v)),
    };
    let Some(lines) = lines else { return vec![extension_row(e, note, What::Idea(Vec::new()))] };
    lines.iter().map(|l| {
        let copy = |t: &str| action(Glyph::Copy, "Copy", "Enter", Act::Copy(host::Clip::Text(t.into())));
        let mut acts = match &l.then {
            Then::Nothing => Vec::new(),
            Then::Copy(t) => vec![copy(t)],
            Then::Open(u) if u.starts_with("https://") || u.starts_with("http://") => vec![action(Glyph::Open, "Open in browser", "Enter", Act::Url(u.clone()))],
            Then::Open(p) => vec![action(Glyph::Open, "Open", "Enter", Act::Open(vec![p.clone()]))],
            Then::Type(t) => vec![action(Glyph::Right, "Go on with it", "Enter", Act::Type(Mode::Home, t.clone()))],
            Then::Do(t) => vec![action(Glyph::Bolt, l.title.clone(), "Enter", Act::Extend(e.id.clone(), t.clone()))],
        };
        if !matches!(l.then, Then::Copy(_)) {
            acts.push(action(Glyph::Copy, "Copy the text", "Ctrl+C", Act::Copy(host::Clip::Text(l.title.clone()))));
        }
        let mut r = extension_row(e, l.note.clone(), What::Idea(acts));
        r.title = l.title.clone();
        r.side = String::new();
        r
    }).collect()
}
