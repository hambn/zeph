//! Reading and writing what was chosen.

use super::{ControlApp, FIND, News};
use crate::{desk, item, prefs, update};
use crate::rivals::{self, Desk};
use crate::run;
use engine::settings::Settings;
use host::keys::Code;
use std::time::Instant;

impl ControlApp {
    /// Keep a value; `None`, or what is normal, takes the line out.
    pub(super) fn put(&mut self, key: &str, value: Option<&str>) {
        self.put_all(&[(key.to_string(), value.map(String::from))]);
    }

    pub(super) fn put_all(&mut self, v: &[(String, Option<String>)]) {
        self.doc = None;
        self.guides.clear();
        // Someone may have edited the file meanwhile.
        self.set = Settings::load();
        let nightly = update::nightly(&self.set);
        for (key, value) in v {
            let normal = |v: &str| prefs::pref(key).is_some_and(|p| prefs::is_normal(p, v));
            self.set.set(key, value.as_deref().filter(|v| !normal(v)));
        }
        if let Err(e) = self.set.save() {
            self.tell(format!("The settings could not be kept: {e}"));
        }
        if update::nightly(&self.set) != nightly {
            // What was found belongs to the other kind.
            if !matches!(self.news, News::Busy(_) | News::Done) {
                self.news = News::Unasked;
            }
            update::soon();
        }
        run::tell("reload");
        self.apply();
    }

    pub fn on(&self, key: &str) -> bool {
        prefs::on(&self.set, key)
    }

    pub(super) fn switch(&mut self, key: &str) {
        let on = !self.on(key);
        // Extensions are off by themselves, all else is on.
        let normal = prefs::on(&Settings::default(), key);
        let v = if on { "yes" } else { "no" };
        self.put(key, (on != normal).then_some(v));
    }

    /// What a text field shows while nobody types in it.
    pub fn text_of(&self, id: &str) -> String {
        if self.typing.as_deref() == Some(id) {
            return self.field.text.clone();
        }
        match prefs::pref(id) {
            Some(_) => prefs::get(&self.set, id).to_string(),
            None => self.drafts.get(id).cloned().unwrap_or_default(),
        }
    }

    /// Done with typing: keep it.
    pub(super) fn settle(&mut self) {
        let Some(id) = self.typing.take() else { return };
        let t = self.field.text.trim().to_string();
        if id == FIND {
            // The search stays until it is ended.
            self.find.set(&self.field.text.clone());
        } else if prefs::pref(&id).is_some() {
            if t != prefs::get(&self.set, &id) {
                self.put(&id, Some(&t));
            }
        } else {
            self.drafts.insert(id, t);
        }
        self.dirty = true;
    }

    pub(crate) fn edit(&mut self, id: &str) {
        if self.typing.as_deref() != Some(id) {
            self.settle();
            self.slid = 0.0;
            let t = if id == FIND { self.find.text.clone() } else { self.text_of(id) };
            self.field.set(&t);
            self.typing = Some(id.to_string());
        }
        self.typed = Instant::now();
        self.dirty = true;
    }

    /// The settings, and every key that was given to a mode.
    pub(super) fn reset_all(&mut self) {
        let keys: Vec<String> = self.pages.iter().flat_map(|p| p.keys()).chain(self.good.iter().map(|e| prefs::extension(&e.0.id))).chain([update::AUTO, update::CHANNEL].map(String::from)).collect();
        self.put_all(&keys.into_iter().map(|k| (k, None)).collect::<Vec<_>>());
        if desk::pretending() || !self.keys.known || !self.facts.installed || self.keys.desk == Desk::Other {
            return self.tell("Everything is as it came");
        }
        let set: Vec<(String, Option<Code>)> = item::MODES.iter().map(|m| m.id()).filter_map(|id| Some((id.clone(), Some(self.keys.main(&id)?)))).collect();
        let default = self.keys.is_default();
        self.arrange("Putting it back…", "Everything is as it came".into(), move || {
            // Each is tried, whatever became of the one before.
            let given = if default { rivals::make_default(false) } else { Ok(()) };
            set.into_iter().map(|(id, old)| rivals::change(&id, old, None)).fold(given, Result::and)
        });
    }
}
