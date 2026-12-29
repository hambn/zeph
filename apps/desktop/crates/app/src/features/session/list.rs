use crate::features::session::power::{self, Power};
use crate::item::{Icon, Row, What};
use crate::launcher::App;
use crate::launcher::rows::row;
use engine::search::{fold, score};
use paint::canvas::Color;

pub fn power_rows(a: &App) -> impl Iterator<Item = (&'static Power, Row)> {
    power::POWER.iter().filter(|p| a.features.session.can(p.needs) == Some(true)).map(|p| (p, row(format!("power:{}", p.call), Icon::Line(p.glyph, Color::rgb(0xff7a7a)), p.name, p.about, What::Session(p.what))))
}

pub fn session(a: &App, q: &str) -> Vec<Row> {
    let q = fold(q);
    let fits = |p: &Power| q.is_empty() || score(&q, &fold(p.name)) >= 40.0 || p.words.split(' ').any(|w| w.starts_with(&q));
    power_rows(a).filter(|r| fits(r.0)).map(|r| r.1).collect()
}
