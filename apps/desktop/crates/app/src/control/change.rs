//! Reading and writing what was chosen.

use super::{ControlApp, FIND, News, PLACE};
use crate::{desk, item, prefs, update};
use crate::rivals::{self, Desk};
use crate::run;
use engine::dirs;
use engine::settings::{self, Settings};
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
            // A line that someone wrote a note about is not taken away.
            let stays = |v: &str| !prefs::says_nothing(key, v) || self.set.is_noted(key);
            let v = value.as_deref().filter(|v| stays(v));
            self.set.set(key, v);
        }
        if v.iter().any(|(k, _)| settings::arranges(k)) {
            self.set.arrange();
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
        self.put(key, Some(if on { "yes" } else { "no" }));
    }

    /// What a text field shows while nobody types in it.
    pub fn text_of(&self, id: &str) -> String {
        if self.typing.as_deref() == Some(id) {
            return self.field.text.clone();
        }
        match prefs::pref(id) {
            Some(_) => prefs::get(&self.set, id).to_string(),
            None if id == PLACE && !self.drafts.contains_key(id) => dirs::short(&settings::folder().to_string_lossy()).into(),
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
        } else if id == PLACE && t == dirs::short(&settings::folder().to_string_lossy()) {
            self.drafts.remove(&id);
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

    /// Keep the settings in the folder that was typed, or in the usual one.
    pub(super) fn place(&mut self, usual: bool) {
        let to = if usual { String::new() } else { self.drafts.get(PLACE).cloned().unwrap_or_default() };
        match settings::move_to(&to) {
            Ok(()) => {
                self.drafts.remove(PLACE);
                self.tell(format!("The settings are in {} now", dirs::short(&settings::folder().to_string_lossy())));
            }
            Err(e) => self.tell(format!("They stay where they are: {e}")),
        }
        self.set = Settings::load();
        run::tell("reload");
        self.look_up();
        self.apply();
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
            let given = if default { menu_key(false) } else { Ok(()) };
            set.into_iter().map(|(id, old)| key(&id, old, None)).fold(given, Result::and)
        });
    }
}

/// Give an action another key, here and in the settings.
pub(super) fn key(id: &str, old: Option<Code>, new: Option<Code>) -> Result<(), String> {
    rivals::change(id, old, new)?;
    rivals::wanted::keep_key(id, new)
}

/// Whether the key of the menu opens Zeph, here and in the settings.
pub(super) fn menu_key(on: bool) -> Result<(), String> {
    rivals::make_default(on)?;
    rivals::wanted::keep_menu(on)
}
