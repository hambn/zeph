use crate::item::{Icon, Mode, Row, What};
use crate::launcher::App;
use crate::launcher::rows::{List, row, tint};
use crate::ui::glyphs::Glyph;
use engine::colors::Shade;
use paint::canvas::Color;

pub fn color(c: u32, title: String, note: String) -> Row {
    row(format!("color:{c:06x}"), Icon::Swatch(Color::rgb(c)), title, note, What::Color(c))
}

/// “navy on #ffcc4d”: two colours to compare.
pub fn pair(q: &str) -> Option<(Shade, Shade)> {
    [" on ", " vs ", " over ", " and "].iter().find_map(|w| {
        let (a, b) = q.split_once(w)?;
        Some((Shade::read(a.trim())?, Shade::read(b.trim())?))
    })
}

pub fn pair_row(q: &str) -> Option<Row> {
    let (a, b) = pair(q)?;
    Some(color(a.code(), format!("{} on {}", a.to_hex(), b.to_hex()), format!("Contrast {:.2} : 1", (a.contrast(&b) * 100.0).floor() / 100.0)))
}

pub fn color_named(s: &Shade) -> Row {
    color(s.code(), s.to_hex(), s.name().0)
}

pub fn colors_named(text: &str) -> Option<Row> {
    (!text.starts_with('#') && !text.contains('(') && text.len() > 2).then(|| Shade::read(text)).flatten().map(|s| color_named(&s))
}

pub fn colors(a: &App, q: &str) -> List {
    let mut rows: Vec<Row> = pair_row(q).or_else(|| Shade::read(q).filter(|_| !q.is_empty()).map(|s| color_named(&s))).into_iter().collect();
    let first = rows.first().map(|r| r.id.clone());
    rows.push(row("", Icon::Line(Glyph::Pipette, tint(Mode::Colors).1), "Pick from the screen", "Point at any colour you can see", What::Pick));
    let mut heads = Vec::new();
    let some = [0xff6363, 0xf5a623, 0x34c77b, 0x2dd4bf, 0x3f82f7, 0xb388ff, 0xff6bd6, 0x1d2027];
    let (list, name) = if a.features.colours.colors.is_empty() { (&some[..], "Some to start with") } else { (&a.features.colours.colors[..], "Recent") };
    let low = q.to_lowercase();
    let old: Vec<Row> = list.iter().map(|c| color_named(&Shade::rgb(*c))).filter(|r| Some(&r.id) != first.as_ref() && (first.is_some() || low.is_empty() || r.note.to_lowercase().contains(&low) || r.title.to_lowercase().contains(&low))).collect();
    if !old.is_empty() {
        heads.push((rows.len(), name.to_string()));
        rows.extend(old);
    }
    (rows, heads)
}

/// A colour, or two of them, typed on the first page.
pub fn answer(a: &App, text: &str, out: &mut Vec<Row>) {
    if a.has(Mode::Colors) {
        let written = text.starts_with('#') || text.contains('(');
        out.extend(pair_row(text).or_else(|| Shade::read(text).filter(|_| written).map(|s| color_named(&s))));
    }
}
