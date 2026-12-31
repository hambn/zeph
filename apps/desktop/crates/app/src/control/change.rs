//! Reading and writing what was chosen.

use super::{ControlApp, FIND, News};
use crate::{desk, item, models, prefs, update};
use crate::rivals::{self, Desk};
use crate::run;
use engine::{dirs, folders};
use engine::settings::{self, Settings};
use host::keys::Code;
use std::path::PathBuf;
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
        if v.iter().any(|(k, _)| k == models::AUTO) {
            models::soon();
        }
        let browse_filter_changed = v.iter().any(|(k, _)| matches!(k.as_str(), "browse.source" | "browse.kind"));
        run::tell("reload");
        self.apply();
        if browse_filter_changed && self.at == super::Nav::Browse && self.browse_searched {
            self.browse_search();
        }
    }

    pub fn on(&self, key: &str) -> bool {
        prefs::on(&self.set, key)
    }

    pub(super) fn switch(&mut self, key: &str) {
        // A tool dimmed by its master switch must be possible to enable in
        // one click. Turning the standalone OCR tool off still leaves Files alone.
        for (mode,master) in [(item::Mode::Ocr,models::OCR_ENABLED),(item::Mode::Stt,models::STT_ENABLED)] {
            if mode.about().is_some_and(|m|prefs::switch(m)==key) && !self.on(master) {
                self.put_all(&[(master.into(),Some("yes".into())),(key.into(),Some("yes".into()))]);
                return;
            }
        }
        let on = !self.on(key);
        self.put(key, Some(if on { "yes" } else { "no" }));
    }

    /// What a text field shows while nobody types in it.
    pub fn text_of(&self, id: &str) -> String {
        if self.typing.as_deref() == Some(id) {
            return self.field.text.clone();
        }
        match prefs::pref(id) {
            _ if is_folder(id) => self.drafts.get(id).cloned().unwrap_or_else(|| place_of(id)),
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
        } else if is_folder(&id) {
            // Moving it takes a press on the button.
            if t == place_of(&id) || t.is_empty() {
                self.drafts.remove(&id);
            } else {
                self.drafts.insert(id, t);
            }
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

    /// Have one of the folders where was typed, or in its usual place.
    pub(super) fn place(&mut self, key: &'static str, usual: bool) {
        let to = if usual { String::new() } else { self.drafts.get(key).cloned().unwrap_or_default() };
        self.later("Moving it…", move || {
            // The launcher would go on writing to the old one.
            let waits = run::waits();
            if waits {
                run::quit();
            }
            let r = move_to(key, &to);
            if waits {
                run::launch("daemon", "");
            }
            Box::new(move |a: &mut ControlApp| {
                a.set = Settings::load();
                a.look_up();
                a.check_facts();
                a.apply();
                match r {
                    Ok(()) => {
                        a.drafts.remove(key);
                        a.tell(format!("It is in {} now", place_of(key)));
                    }
                    Err(e) => a.tell(format!("It stays where it is: {e}")),
                }
            })
        });
    }

    /// The settings, and every key that was given to a mode.
    pub(super) fn reset_all(&mut self) {
        let keys: Vec<String> = self
            .pages
            .iter()
            .flat_map(|p| p.keys())
            .chain(self.good.iter().map(|e| prefs::extension(&e.0.id)))
            .chain(
                [
                    update::AUTO,
                    update::CHANNEL,
                    models::AUTO,
                    models::OCR_ENABLED,
                    models::STT_ENABLED,
                    models::TTS_ENABLED,
                    "browse.kind",
                    "browse.source",
                    models::CHOSEN,
                    models::OCR_MODELS,
                    models::CLIPBOARD_MODELS,
                    models::STT_MODELS,
                    models::TTS_MODELS,
                    "memory.idle",
                    "memory.active",
                ]
                .map(String::from),
            )
            .collect();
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

/// Whether this is one of the folders of Zeph, and not only a text.
pub(super) fn is_folder(id: &str) -> bool {
    id == folders::SETTINGS || folders::ALL.contains(&id)
}

/// Where one of them is.
pub(super) fn path_of(key: &str) -> PathBuf {
    if key == folders::SETTINGS { settings::folder() } else { folders::now(key) }
}

/// The same, as it is written.
fn place_of(key: &str) -> String {
    dirs::short(&dirs::text(&path_of(key)))
}

fn move_to(key: &str, to: &str) -> std::io::Result<()> {
    if key == folders::SETTINGS {
        return settings::move_to(to);
    }
    let at = folders::move_to(key, to)?;
    let mut s = Settings::load();
    s.set(key, at.as_deref());
    s.save()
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
