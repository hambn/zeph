use crate::features::convert::card;
use crate::item::{Icon, Mode, Row, What};
use crate::launcher::App;
use crate::launcher::rows::{List, examples, of, row, tint};
use crate::ui::glyphs::Glyph;
use engine::{convert, maths, time};
use paint::canvas::Color;

pub fn converted_to(x: maths::Answer) -> Row {
    let (g, c) = if matches!(x.kind, "World clock" | "Dates") { (Glyph::Clock, Color::rgb(0x2dd4bf)) } else { tint(Mode::Convert) };
    row("", Icon::Line(g, c), x.result.clone(), x.asked.clone(), What::Answer(x))
}

pub fn clock(a: &App, k: convert::Clocks) -> Row {
    let x = k.answer(a.features.convert.shift);
    row(format!("clock:{}", k.to.name), Icon::Line(Glyph::Clock, Color::rgb(0x2dd4bf)), x.result.clone(), x.asked, What::Clock(k))
}

/// Before a graph, but not where Maths has an answer.
pub fn answer(a: &App, text: &str, out: &mut Vec<Row>) {
    if a.has(Mode::Convert) && !out.iter().any(|r| matches!(r.what, What::Answer(_))) {
        out.splice(0..0, converted(a, text));
    }
}

/// The same moment in other places.
pub fn elsewhere(a: &App, k: &convert::Clocks) -> Vec<Row> {
    static MANY: std::sync::OnceLock<Vec<convert::Spot>> = std::sync::OnceLock::new();
    let at = k.at + a.features.convert.shift * 60;
    let mine = time::Local::at(&k.from.zone, at);
    MANY.get_or_init(|| convert::Spot::others(&[])).iter().filter(|s| s.name != k.from.name && s.name != k.to.name).map(|s| {
        let l = time::Local::at(&s.zone, at);
        let icon = card::flag(&s.country).map_or(Icon::Line(Glyph::Globe, Color::rgb(0x9aa4b2)), Icon::Emoji);
        let note = format!("{}  ·  {}", &l.date.weekday()[..3], convert::apart(l.offset - mine.offset, &k.from.name));
        let mut r = row(format!("clock:{}", s.name), icon, s.name.clone(), note, What::Clock(convert::Clocks { to: s.clone(), ..k.clone() }));
        r.side = l.clock();
        r
    }).collect()
}

pub fn converted(a: &App, q: &str) -> Option<Row> {
    if let Some(k) = Some(q).filter(|q| q.len() < 200).and_then(convert::Clocks::read) {
        return Some(clock(a, k));
    }
    if let Some(x) = convert::answer(q) {
        return Some(converted_to(x));
    }
    Some(match convert::currency(q, a.features.convert.rates.as_ref(), &crate::features::convert::money(a))? {
        Some(x) => converted_to(x),
        None => of(Mode::Convert, "Get today’s exchange rates", "From the European Central Bank; nothing you typed is sent", What::Ask(Mode::Convert, q.into())),
    })
}

pub fn conversions(a: &App, q: &str) -> List {
    if !q.is_empty() {
        let mut rows: Vec<Row> = converted(a, q).into_iter().collect();
        if let Some(What::Clock(k)) = rows.first().map(|r| r.what.clone()) {
            rows.extend(elsewhere(a, &k));
            return (rows, vec![(1, "At the same moment".into())]);
        }
        return (rows, Vec::new());
    }
    let list = [("12 kg to lb", "Weight"), ("5 ft 11 in to cm", "Length"), ("72 f to c", "Temperature"), ("100 km/h to mph", "Speed"), ("3 cups to ml", "Volume"), ("50 usd in eur", "Currency"), ("time in tokyo", "Time zones"), ("5pm london in new york", "Between cities"), ("days until 1 january", "Dates")];
    (examples(Mode::Convert, &list), vec![(0, "Try".into())])
}
