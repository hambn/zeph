//! The models that read pictures, in the settings window: which there are, the
//! way to have them, and to newer ones.

use super::parts::{Below, Control, Do, Group, Row};
use super::{ControlApp, News};
use crate::models::{self, CHOSEN, ON};
use crate::run;
use crate::ui::glyphs::Glyph;
use engine::models::{Change, Model, OCR};
use engine::settings::Settings;
use engine::{files, net};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

const NONE: &str = "Nothing can be read in pictures without a model";

/// What is fetched right now.
pub struct Getting {
    names: String,
    got: u64,
    size: u64,
    stop: Arc<AtomicBool>,
}

/// "one, two and three"
fn joined(v: &[&str]) -> String {
    match v {
        [all @ .., last] if !all.is_empty() => format!("{} and {last}", all.join(", ")),
        v => v.concat(),
    }
}

impl ControlApp {
    /// Look at which ones are here.
    pub(super) fn look_at_models(&mut self) {
        self.models = engine::models::all(OCR).into_iter().map(|m| {
            let here = m.is_here();
            (m, here)
        }).collect();
        self.best = engine::models::best(OCR);
    }

    /// Whether one is there and used.
    fn is_used(&self, id: &str) -> bool {
        self.models.iter().any(|m| m.1 && m.0.id == id) && models::chosen(&self.set).iter().any(|c| c == id)
    }

    pub(crate) fn readers(&self) -> Vec<Group> {
        let on = self.on(ON);
        if !on && !self.models.iter().any(|m| m.1) {
            return Vec::new();
        }
        let mut rows = Vec::new();
        if let Some(g) = &self.getting {
            let mut r = Row::line(Glyph::Download, format!("Fetching {}", g.names), format!("{} of {}", files::size(g.got), files::size(g.size)));
            r = r.below(Below::Bar(g.got as f32 / g.size.max(1) as f32, self.kit.accent));
            rows.push(if g.stop.load(Relaxed) { r } else { r.button("Stop", Do::Halt) });
        } else if on && !self.models.iter().any(|m| self.is_used(&m.0.id)) {
            let best: Vec<&Model> = self.models.iter().filter(|m| !m.1 && self.best.contains(&m.0.id)).map(|m| &m.0).collect();
            if !best.is_empty() {
                let names = joined(&best.iter().map(|m| m.name.as_str()).collect::<Vec<_>>());
                let mut r = Row::line(Glyph::Download, format!("Get what is recommended: {names}"), "").button(format!("Download, {}", files::size(best.iter().map(|m| m.size()).sum())), Do::GetBest);
                r.warn = NONE.into();
                rows.push(r);
            }
        }
        // What is here already only has to be turned on. It says so itself: a
        // line above would push its switch away from under the pointer.
        let mut idle = on && rows.is_empty() && !self.models.iter().any(|m| self.is_used(&m.0.id));
        for (m, here) in &self.models {
            let mut r = Row::new(&m.name, &m.about, Control::None);
            if m.is_known() {
                r.note = format!("{}. {}", files::size(m.size()), m.about);
            }
            if self.best.contains(&m.id) {
                r.tag = "Recommended";
            }
            if *here {
                let used = self.is_used(&m.id);
                let drop = Do::DropModel(m.id.clone());
                r.control = Control::Turn(Do::UseModel(m.id.clone(), !used), used);
                if std::mem::take(&mut idle) {
                    r.warn = NONE.into();
                }
                r = r.small(Glyph::Trash, if m.is_known() { drop } else { Do::Ask(format!("Put the model “{}” into the trash?", m.name), "Remove", Box::new(drop)) });
            } else if on {
                r = r.button("Download", Do::GetModel(m.id.clone()));
            } else {
                continue;
            }
            rows.push(r);
        }
        vec![Group { title: "Models that read pictures".into(), rows }]
    }

    pub(super) fn get_best(&mut self) {
        let ids: Vec<String> = self.models.iter().filter(|m| !m.1 && self.best.contains(&m.0.id)).map(|m| m.0.id.clone()).collect();
        self.get_models(&ids);
    }

    pub(super) fn get_models(&mut self, ids: &[String]) {
        let all: Vec<Model> = self.models.iter().filter(|m| ids.contains(&m.0.id)).map(|m| m.0.clone()).collect();
        let to = all.iter().map(|m| (m.name.clone(), m.size())).collect();
        self.fetching(to, all, |m, tell| m.fetch(tell), |a, got| {
            a.set = Settings::load();
            let mut ids = models::chosen(&a.set);
            got.iter().for_each(|m| models::choose(&mut ids, m, true, &a.models));
            a.put(CHOSEN, Some(&ids.join(", ")));
        });
    }

    /// Fetch several, one after the other, and then go on with those that came.
    fn fetching<T: Send + 'static>(&mut self, what: Vec<(String, u64)>, all: Vec<T>, get: fn(&T, &mut dyn FnMut(u64) -> bool) -> Result<(), String>, then: fn(&mut ControlApp, Vec<T>)) {
        if self.busy.is_some() {
            return self.tell("One thing at a time");
        }
        let stop = Arc::new(AtomicBool::new(false));
        let names = joined(&what.iter().map(|w| w.0.as_str()).collect::<Vec<_>>());
        self.getting = Some(Getting { names, got: 0, size: what.iter().map(|w| w.1).sum(), stop: stop.clone() });
        let (out, wake) = self.teller();
        self.later("Fetching…", move || {
            let (mut done, mut last, mut wrong, mut got) = (0, Instant::now(), None, Vec::new());
            for (t, (_, size)) in all.into_iter().zip(what) {
                let r = get(&t, &mut |n| {
                    if last.elapsed() > Duration::from_millis(100) {
                        last = Instant::now();
                        let n = done + n;
                        let _ = out.send((false, Box::new(move |a: &mut ControlApp| {
                            if let Some(g) = &mut a.getting {
                                g.got = n;
                            }
                        })));
                        wake();
                    }
                    !stop.load(Relaxed)
                });
                if let Err(e) = r {
                    wrong = Some(e);
                    break;
                }
                done += size;
                got.push(t);
            }
            Box::new(move |a: &mut ControlApp| {
                a.getting = None;
                a.check_facts();
                match wrong {
                    Some(e) if e == net::STOPPED => a.tell("Stopped"),
                    Some(e) => a.tell(format!("That did not work: {e}")),
                    None => a.tell("It is here"),
                }
                if !got.is_empty() {
                    then(a, got);
                }
            })
        });
    }

    pub(super) fn halt(&mut self) {
        if let Some(g) = &self.getting {
            g.stop.store(true, Relaxed);
        }
    }

    pub(super) fn use_model(&mut self, id: &str, on: bool) {
        let Some(m) = self.models.iter().find(|m| m.0.id == id).map(|m| m.0.clone()) else { return };
        self.set = Settings::load();
        let mut ids = models::chosen(&self.set);
        models::choose(&mut ids, &m, on, &self.models);
        self.put(CHOSEN, Some(&ids.join(", ")));
    }

    pub(super) fn drop_model(&mut self, id: &str) {
        let Some(m) = self.models.iter().find(|m| m.0.id == id).map(|m| m.0.clone()) else { return };
        match m.remove() {
            Ok(()) => {
                self.use_model(id, false);
                self.tell(format!("{} is gone", m.name));
            }
            Err(e) => self.tell(format!("It could not be removed: {e}")),
        }
        self.check_facts();
    }

    /// The part of the page for newer versions that is about them.
    pub(super) fn check_models(&mut self) {
        if self.busy.is_some() {
            return self.tell("One thing at a time");
        }
        self.fresh = News::Busy("Asking…");
        let ids = models::chosen(&self.set);
        self.later("Asking…", move || {
            let n = match models::look(&ids) {
                Ok(v) if v.is_empty() => News::Same,
                Ok(v) => News::Newer(v),
                Err(e) => News::Failed(e),
            };
            Box::new(move |a: &mut ControlApp| {
                a.fresh = n;
                a.check_facts();
            })
        });
    }

    pub(super) fn update_models(&mut self) {
        if self.busy.is_some() {
            return self.tell("One thing at a time");
        }
        let News::Newer(v) = std::mem::replace(&mut self.fresh, News::Unasked) else { return };
        let what = v.iter().map(|c| (c.to.name.clone(), c.to.size())).collect();
        self.fetching(what, v, |c, tell| c.make(tell), |a, made| {
            a.set = Settings::load();
            if models::put(&mut a.set, &made) {
                let ids = models::chosen(&a.set).join(", ");
                a.put(CHOSEN, Some(&ids));
            } else {
                run::tell("reload");
            }
            a.fresh = News::Done;
        });
    }

    /// Whether there is anything about models to keep new.
    pub(super) fn has_models(&self) -> bool {
        self.on(ON) || self.models.iter().any(|m| m.1)
    }

    /// The row for what could be fetched.
    pub(super) fn changes(v: &[Change]) -> Row {
        let names = joined(&v.iter().map(|c| c.to.name.as_str()).collect::<Vec<_>>());
        let size = files::size(v.iter().map(|c| c.to.size()).sum());
        let gone = v.iter().any(|c| c.from.is_some());
        Row::line(Glyph::Download, format!("{names} can be better"), format!("Fetches {size}{}. Pictures are read again with it, little by little", if gone { ", in place of the one you have" } else { "" })).button("Update", Do::UpdateModels)
    }

    /// The same as on the page of the files, while one is fetched.
    pub(super) fn progress(&self) -> Option<Row> {
        self.getting.as_ref()?;
        self.readers().into_iter().next()?.rows.into_iter().next()
    }
}
