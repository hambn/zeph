//! The way to a newer version.

use crate::control::{Commits, ControlApp, News};
use crate::control::parts::{Below, Control, Do, Group, Nav, Row};
use crate::here::GOES_ON;
use crate::item::Icon;
use crate::{models, prefs};
use crate::ui::glyphs::Glyph;
use crate::update::{self, Package};
use engine::{dirs, files};
use paint::canvas::Color;

/// How many lines of what is new are shown.
const LINES: usize = 8;

/// How it stands with newer versions, where that is the same for each way to one.
fn state<T>(news: &News<T>, unasked: &str, same: &str, check: Do, newer: impl FnOnce(&T) -> Row) -> Row {
    match news {
        News::Unasked => Row::line(Glyph::Download, "Updates", unasked).button("Check", check),
        News::Busy(t) => Row::line(Glyph::Clock, *t, "You can go on with other things"),
        News::Same => Row::line(Glyph::Check, "Up to date", same).button("Check", check),
        News::Newer(n) => newer(n),
        News::Failed(e) => {
            let mut r = Row::line(Glyph::Download, "That did not work", "").button("Try again", check);
            r.warn = e.clone();
            r
        }
        News::Done => Row::line(Glyph::Check, "Updated", if GOES_ON { "The new version is in place. This window goes on in it as soon as nothing here is half done" } else { "The new version is in place" }),
    }
}

impl ControlApp {
    pub(in crate::control) fn update(&self) -> Vec<Group> {
        let mut rows = Vec::new();
        if self.facts.installed && self.facts.package != Some(Package::Other) {
            if let Some(p) = prefs::pref(update::CHANNEL) {
                let mut r = self.row_of(p);
                r.icon = Some(Icon::Line(Glyph::Stack, Color(0xc8f0f2f6)));
                if update::is_nightly() && !update::nightly(&self.set) {
                    r.note = "You have a nightly version now, and keep it until a newer stable one is out".into();
                }
                rows.push(r);
            }
        }
        if self.facts.package == Some(Package::Other) {
            rows.push(Row::line(Glyph::Download, "Updates", "A package of your system holds Zeph, and newer versions come the same way"));
        } else if self.facts.installed {
            rows.push(state(&self.news, &format!("You have {}. Check asks GitHub, where Zeph is published, for a newer one", update::VERSION), &format!("There is nothing newer than {}", update::VERSION), Do::Check, |r| {
                let lines = r.notes.iter().take(LINES).cloned().collect::<Vec<_>>();
                let row = Row::line(Glyph::Download, format!("Zeph {} is there", r.version), format!("Fetches {} and puts it in place{}. Your settings, keys and history stay.", files::size(r.size), if self.facts.package.is_some() { ", for which your system asks for a password" } else { "" })).button("Update", Do::Update);
                if lines.is_empty() { row } else { row.below(Below::Lines(lines)) }
            }));
        } else {
            rows.push(Row::line(Glyph::Download, "Updates", "Once Zeph is installed, it can fetch newer versions").button("Install", Do::Go(Nav::Setup)));
        }
        if self.facts.installed && self.facts.package.is_none() {
            let on = update::on(&self.set);
            let mut auto = Row::new("Update by itself", if GOES_ON { "Asks every hour, and puts a newer version in place while the launcher is closed. This window goes on in it by itself" } else { "Asks every hour, and puts a newer version in place while Zeph and this window are closed" }, Control::Turn(Do::Auto, on)).reset(on, Do::Auto);
            auto.icon = Some(Icon::Line(Glyph::Restart, Color(0xc8f0f2f6)));
            rows.push(auto);
        }
        let mut v = vec![Group { title: String::new(), rows }];
        if self.has_models() {
            let mut rows = vec![self.progress().unwrap_or_else(|| state(&self.fresh, "Asks GitHub, where Zeph is published, whether there are better ones than those you use", "The models you use are the best there are", Do::CheckModels, |v| ControlApp::changes(v)))];
            if matches!(self.fresh, News::Done) && self.getting.is_none() {
                rows[0].note = "The new ones are in place".into();
            }
            if let Some(p) = prefs::pref(models::AUTO) {
                let mut r = self.row_of(p);
                r.icon = Some(Icon::Line(Glyph::Restart, Color(0xc8f0f2f6)));
                rows.push(r);
            }
            v.push(Group { title: "Models that read pictures".into(), rows });
        }
        if let Some(src) = &self.facts.source {
            let news = state(&self.built, "Asks the place the source came from, with git", "There is nothing newer", Do::CheckSource, |Commits(said, n)| {
                Row::line(Glyph::Download, if *n == 1 { "One change is waiting".into() } else { format!("{n} changes are waiting") }, "Builds the new version and puts it in place of this one").button("Build", Do::Build).below(Below::Lines(said.clone()))
            });
            let path = src.to_string_lossy();
            let place = Row::line(Glyph::Folder, "Source", dirs::short(&path)).small(Glyph::Folder, Do::Open(path.into_owned()));
            v.push(Group { title: "From the source".into(), rows: vec![news, place] });
        }
        v
    }
}
