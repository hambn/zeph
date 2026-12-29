//! What narrows a list down, shown as chips in front of the text: ".pdf",
//! "in Downloads", "this week". Every feature says which it understands; what
//! they share is here.

use crate::item::*;
use crate::launcher::App;
use crate::ui::glyphs::Glyph;
use engine::search::fold;

#[derive(Clone, Debug, PartialEq)]
pub enum Filter {
    /// The end of a file's name, without its dot.
    Ext(String),
    /// Below this folder.
    In(String),
    /// Changed, copied or written within so many days, and how to say it.
    Since(&'static str, u32),
    /// At least so many bytes.
    Over(u64),
    Under(u64),
    /// Only from this site.
    Site(String),
    /// Windows of one application.
    Of(String),
}
use crate::features;
use Filter::*;

const TIMES: [(&str, &str, u32); 4] = [("Today", "today", 1), ("This week", "week this-week recent", 7), ("This month", "month this-month", 31), ("This year", "year this-year", 366)];
/// As file sizes are shown.
pub const MB: u64 = 1_000_000;

impl Filter {
    pub fn label(&self) -> String {
        match self {
            Ext(e) => format!(".{e}"),
            In(p) if p.trim_end_matches('/') == engine::dirs::home().to_string_lossy().trim_end_matches('/') => "Home".into(),
            In(p) => p.trim_end_matches('/').rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("/").to_string(),
            Since(n, _) => n.to_string(),
            Over(n) => format!("> {}", engine::files::size(*n).replace(".0 ", " ")),
            Under(n) => format!("< {}", engine::files::size(*n).replace(".0 ", " ")),
            Site(s) | Of(s) => s.clone(),
        }
    }

    pub fn glyph(&self) -> Glyph {
        match self {
            Ext(_) => Glyph::File,
            In(_) => Glyph::Folder,
            Since(..) => Glyph::Clock,
            Over(_) | Under(_) => Glyph::Stack,
            Site(_) => Glyph::Globe,
            Of(_) => Glyph::Window,
        }
    }

    /// Two of these would say the same thing twice.
    fn like(&self, o: &Filter) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(o) && !matches!(self, Ext(_))
    }
}

pub fn add(list: &mut Vec<Filter>, f: Filter) {
    list.retain(|x| !x.like(&f) && *x != f);
    list.push(f);
}

/// The filter for a time that is named: "week".
pub fn time(q: &str) -> Option<Filter> {
    TIMES.iter().find(|t| t.1.split(' ').any(|n| n == q)).map(|t| Since(t.0, t.2))
}

/// All the times, to choose from.
pub fn times() -> impl Iterator<Item = Filter> {
    TIMES.iter().map(|t| Since(t.0, t.2))
}

/// A word that can mean nothing else, taken as soon as a space follows.
pub fn sure(mode: Mode, w: &str) -> Option<Filter> {
    match mode {
        // The first page takes the kind of a file, and nothing else.
        Mode::Home => features::files::filters::ending(w),
        m => features::of(m).and_then(|f| f.sure(w)),
    }
}

/// What a word could mean, to be taken with Tab.
pub fn maybe(a: &App, w: &str) -> Option<Filter> {
    let q = fold(w.trim_start_matches("in:"));
    if q.len() < 2 {
        return None;
    }
    let f = sure(a.mode, w).or_else(|| features::of(a.mode).and_then(|f| f.maybe(a, &q)));
    f.filter(|f| !a.filters.contains(f))
}

/// The tab whose name is typed: "pictures".
pub fn tab(a: &App, w: &str) -> Option<usize> {
    let q = fold(w);
    let near = |t: &String| fold(t).starts_with(&q);
    (q.len() > 2 && features::of(a.mode).is_some_and(|f| f.tabs_by_name())).then(|| a.tabs.iter().position(near)).flatten().filter(|i| *i > 0 && *i != a.tab)
}

/// What the button beside the field offers.
pub fn menu(a: &App) -> Vec<Action> {
    let v = features::of(a.mode).map_or_else(Vec::new, |f| f.offers(a));
    let on = |f: &Filter| a.filters.contains(f);
    let mut out: Vec<Action> = v
        .into_iter()
        .map(|f| {
            let name = match &f {
                In(_) => format!("In {}", f.label()),
                Over(_) => format!("Larger than {}", f.label().trim_start_matches("> ")),
                _ => f.label(),
            };
            action(if on(&f) { Glyph::Check } else { f.glyph() }, name, "", Act::Filter(f))
        })
        .collect();
    if !a.filters.is_empty() {
        out.insert(0, action(Glyph::Close, "Remove all filters", "", Act::NoFilters));
    }
    out
}

pub fn days(a: &App) -> Option<u32> {
    a.filters.iter().find_map(|f| if let Since(_, d) = f { Some(*d) } else { None })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_become_filters() {
        assert_eq!(sure(Mode::Files, ".PDF"), Some(Ext("pdf".into())));
        assert_eq!(sure(Mode::Files, ">10mb"), Some(Over(10 * MB)));
        assert_eq!(sure(Mode::Files, "<1.5g"), Some(Under(1500 * MB)));
        assert_eq!(sure(Mode::Web, "site:x.com"), Some(Site("x.com".into())));
        assert_eq!(sure(Mode::Files, "..."), None);
        assert_eq!(sure(Mode::Maths, "<10"), None);
        let mut v = vec![Ext("pdf".into()), Since("Today", 1)];
        add(&mut v, Since("This week", 7));
        add(&mut v, Ext("docx".into()));
        assert_eq!(v, [Ext("pdf".into()), Since("This week", 7), Ext("docx".into())]);
    }
}
