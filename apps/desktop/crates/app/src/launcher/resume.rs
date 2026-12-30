//! Carrying on where the launcher was left, if that is wanted: when it was
//! closed without doing anything, it opens again as it was.

use super::filters::{self, Filter};
use super::App;
use crate::item::{Mode, What, named};
use crate::tools;
use engine::{dirs, time};
use std::fs;
use std::path::PathBuf;

const KEY: &str = "home.resume";
pub const TIMES: &[&str] = &["Off", "For 5 minutes", "For an hour", "Always"];

/// How it was left.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Left {
    /// In seconds, as the clock says.
    when: u64,
    pub mode: Option<Mode>,
    tab: usize,
    text: String,
    at: usize,
    filters: Vec<Filter>,
    came: Option<String>,
    literal: String,
    row: Back,
}

/// The row to go back to as soon as it is found again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Back {
    pub id: String,
    /// The folder gone into beside the list, and what was selected there.
    inside: Option<(String, String)>,
}

/// For how many seconds it is kept, if it is at all.
fn lasts(a: &App) -> Option<u64> {
    match a.world.set.get(KEY) {
        Some("For 5 minutes") => Some(300),
        Some("For an hour") => Some(3600),
        Some("Always") => Some(u64::MAX),
        _ => None,
    }
}

/// For a launcher that does not stay in the background.
fn file() -> PathBuf {
    dirs::state().join("left")
}

impl App {
    /// Close it, as nothing was done with it.
    pub fn put_aside(&mut self) {
        if std::mem::replace(&mut self.want_hide, true) || lasts(self).is_none() {
            return;
        }
        let goes_on = tools::of(self.mode).is_none_or(|f| f.resumes());
        if !goes_on || (self.mode == Mode::Home && self.field.text.trim().is_empty() && self.filters.is_empty()) {
            return;
        }
        let row = self.list.rows.get(self.list.sel);
        let inside = self.browser.as_ref().filter(|b| b.focus && matches!(row.map(|r| &r.what), Some(What::File(_))));
        self.left = Some(Left {
            when: time::now(),
            mode: Some(self.mode),
            tab: self.tab,
            text: self.field.text.clone(),
            at: self.field.at,
            filters: self.filters.clone(),
            came: self.came.clone(),
            literal: self.literal.clone(),
            row: Back { id: row.map_or_else(String::new, |r| r.id.clone()), inside: inside.map(|b| (b.dir.clone(), b.items.get(b.at).map_or_else(String::new, |i| i.path.clone()))) },
        });
    }

    /// What there is to carry on with, if it is opened in this mode.
    pub(super) fn left_in(&mut self, mode: Mode) -> Option<Left> {
        let left = self.left.take();
        let lasts = lasts(self)?;
        let left = left.or_else(|| {
            let s = fs::read_to_string(file()).ok()?;
            let _ = fs::remove_file(file());
            Left::read(&s)
        })?;
        let here = left.mode.filter(|m| matches!(m, Mode::Home | Mode::Help) || self.world.has(*m))?;
        (time::now().saturating_sub(left.when) <= lasts && (mode == Mode::Home || mode == here)).then_some(left)
    }

    pub(super) fn resume(&mut self, l: Left) {
        // As it is entered, but for what the tool still knows from before.
        self.mode = l.mode.unwrap_or(Mode::Home);
        (self.tab, self.filters, self.came, self.literal) = (l.tab, l.filters, l.came, l.literal);
        self.waits = None;
        self.tools.library.naming = None;
        self.field.set(&l.text);
        if l.text.is_char_boundary(l.at) {
            (self.field.at, self.field.from) = (l.at, l.at);
        }
        self.back = Some(l.row);
        self.rebuild(false);
        self.list.scroll.jump(self.list.scroll.to);
        self.find_files();
        self.ask_extension();
    }

    /// Going back into a folder, now that the one of the row is there.
    pub(super) fn back_inside(&mut self) {
        let Some((dir, on)) = self.back.as_mut().and_then(|b| b.inside.take()) else { return };
        let Some(b) = &mut self.browser else { return };
        b.focus = true;
        if dir != b.dir && std::path::Path::new(&dir).starts_with(&b.root) {
            self.browse(dir);
        }
        if let Some(b) = &mut self.browser {
            b.at = b.items.iter().position(|i| i.path == on).unwrap_or(0);
            super::view::show_inside(b);
        }
    }

    /// Before the program ends.
    pub fn keep_left(&mut self) {
        if let Some(l) = self.left.take() {
            let _ = dirs::write(&file(), l.write().as_bytes());
        }
    }
}

/// Everything in the way of one line for each thing.
fn plain(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t")
}

fn full(s: &str) -> String {
    let mut out = String::new();
    let mut c = s.chars();
    while let Some(x) = c.next() {
        out.push(match x {
            '\\' => match c.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                x => x.unwrap_or('\\'),
            },
            x => x,
        });
    }
    out
}

impl Left {
    fn write(&self) -> String {
        let mode = self.mode.and_then(|m| m.about()).map_or_else(|| if self.mode == Some(Mode::Help) { "?".into() } else { String::new() }, |m| m.id());
        let mut v = vec![("when", self.when.to_string()), ("mode", mode), ("tab", self.tab.to_string()), ("text", self.text.clone()), ("at", self.at.to_string()), ("literal", self.literal.clone()), ("row", self.row.id.clone())];
        v.extend(self.came.clone().map(|c| ("came", c)));
        v.extend(self.row.inside.iter().flat_map(|(d, i)| [("dir", d.clone()), ("on", i.clone())]));
        v.extend(self.filters.iter().map(|f| match f {
            Filter::Ext(s) => ("ext", s.clone()),
            Filter::In(s) => ("in", s.clone()),
            Filter::Since(_, d) => ("since", d.to_string()),
            Filter::Over(n) => ("over", n.to_string()),
            Filter::Under(n) => ("under", n.to_string()),
            Filter::Site(s) => ("site", s.clone()),
            Filter::Of(s) => ("of", s.clone()),
        }));
        v.into_iter().map(|(k, v)| format!("{k}\t{}\n", plain(&v))).collect()
    }

    fn read(s: &str) -> Option<Left> {
        let mut l = Left { mode: Some(Mode::Home), ..Left::default() };
        for (k, v) in s.lines().filter_map(|l| l.split_once('\t')) {
            let v = full(v);
            let n = || v.parse::<u64>().ok();
            let filter = match k {
                "ext" => Some(Filter::Ext(v)),
                "in" => Some(Filter::In(v)),
                "since" => n().and_then(|n| filters::times().find(|f| matches!(f, Filter::Since(_, d) if *d as u64 == n))),
                "over" => n().map(Filter::Over),
                "under" => n().map(Filter::Under),
                "site" => Some(Filter::Site(v)),
                "of" => Some(Filter::Of(v)),
                _ => {
                    match k {
                        "when" => l.when = n()?,
                        "mode" if v == "?" => l.mode = Some(Mode::Help),
                        "mode" if !v.is_empty() => l.mode = Some(named(&v)?),
                        "tab" => l.tab = n()? as usize,
                        "at" => l.at = n()? as usize,
                        "text" => l.text = v,
                        "literal" => l.literal = v,
                        "row" => l.row.id = v,
                        "came" => l.came = Some(v),
                        "dir" => l.row.inside = Some((v, String::new())),
                        "on" => l.row.inside.as_mut()?.1 = v,
                        _ => {}
                    }
                    None
                }
            };
            l.filters.extend(filter);
        }
        Some(l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_written_is_read_back() {
        let l = Left {
            when: 7,
            mode: Some(Mode::Files),
            tab: 2,
            text: "a \\n b\nc\td".into(),
            at: 3,
            filters: vec![Filter::Ext("pdf".into()), Filter::In("/a\tb".into()), Filter::Since("This week", 7), Filter::Over(5)],
            came: Some("f".into()),
            literal: String::new(),
            row: Back { id: "file:/x".into(), inside: Some(("/x/y".into(), "/x/y/z".into())) },
        };
        assert_eq!(Left::read(&l.write()), Some(l));
        for m in [Mode::Home, Mode::Help, Mode::Maths] {
            let l = Left { mode: Some(m), ..Left::default() };
            assert_eq!(Left::read(&l.write()), Some(l));
        }
        assert_eq!(Left::read("mode\tnonsense\n"), None);
    }
}
