//! The models that read pictures: which of them are chosen, and the launcher
//! keeping them new, for who wants that.

use crate::launcher::App;
use crate::{desk, prefs};
use engine::models::{self, Change, Model, OCR};
use engine::settings::Settings;
use engine::{dirs, time};
use std::path::PathBuf;

/// Whether pictures are read.
pub const ON: &str = "files.pictures";
/// The models that do it, of those that are here.
pub const CHOSEN: &str = "files.models";
/// Whether better ones are fetched without being asked for.
pub const AUTO: &str = "update.models";

const DAY: u64 = 86400;

pub fn chosen(s: &Settings) -> Vec<String> {
    prefs::list(s, CHOSEN).into_iter().map(String::from).collect()
}

/// Use a model or not. One that does all by itself takes the place of another
/// that does; those for other letters are used along with it.
pub fn choose(ids: &mut Vec<String>, m: &Model, on: bool, all: &[(Model, bool)]) {
    ids.retain(|i| *i != m.id && !(on && m.base && all.iter().any(|o| o.0.base && o.0.id == *i)));
    if on {
        ids.push(m.id.clone());
    }
}

pub fn look(ids: &[String]) -> Result<Vec<Change>, String> {
    models::look(OCR, &ids.iter().map(String::as_str).collect::<Vec<_>>())
}

/// Written when the launcher last asked.
fn stamp() -> PathBuf {
    dirs::state().join("models")
}

fn due() -> u64 {
    let last = std::fs::metadata(stamp()).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    last.map_or(0, |t| (t.as_secs() + DAY).min(time::now() + DAY))
}

/// Have the launcher ask as soon as it hears that it should.
pub fn soon() {
    let _ = std::fs::remove_file(stamp());
}

/// When the launcher asks for better models, once that was looked up.
#[derive(Default)]
pub struct Auto {
    next: Option<u64>,
    asking: bool,
}

impl App {
    /// Look for better models once a day, and have them in place of what is
    /// here. Gives after how many milliseconds to come back.
    pub fn keep_models(&mut self) -> Option<u32> {
        let s = &self.world.set;
        if !prefs::on(s, AUTO) || !prefs::on(s, ON) || desk::pretending() {
            self.models.next = None;
            return None;
        }
        if self.models.asking {
            return None;
        }
        let now = time::now();
        let next = *self.models.next.get_or_insert_with(due);
        if now < next {
            return Some((next - now) as u32 * 1000);
        }
        self.models.asking = true;
        let ids = chosen(s);
        self.kit.work.apart(move || {
            let r = look(&ids);
            if r.is_ok() {
                let _ = std::fs::write(stamp(), "");
            }
            let made: Vec<Change> = r.unwrap_or_default().into_iter().filter(|c| c.make(&mut |_| true).is_ok()).collect();
            Some(Box::new(move |a: &mut App| {
                a.models = Auto { next: Some(time::now() + DAY), asking: false };
                if !made.is_empty() {
                    let mut set = Settings::load();
                    if put(&mut set, &made) {
                        let _ = set.save();
                    }
                    a.reload();
                }
            }))
        });
        None
    }
}

/// Write down what took the place of what. False when all kept their names.
pub fn put(set: &mut Settings, made: &[Change]) -> bool {
    let old = chosen(set);
    let mut ids = old.clone();
    made.iter().for_each(|c| c.apply(&mut ids));
    let v = ids.join(", ");
    set.set(CHOSEN, Some(v.as_str()).filter(|v| !prefs::says_nothing(CHOSEN, v)));
    ids != old
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_for_all_and_others_along() {
        let all: Vec<(Model, bool)> = models::all(OCR).into_iter().map(|m| (m, true)).collect();
        let of = |id: &str| all.iter().find(|m| m.0.id == id).unwrap().0.clone();
        let mut ids = chosen(&Settings::default());
        assert!(ids.len() == 1 && of(&ids[0]).base, "the normal one is there and enough");
        choose(&mut ids, &of("cyrillic"), true, &all);
        choose(&mut ids, &of("exact"), true, &all);
        assert_eq!(ids, ["cyrillic", "exact"]);
        choose(&mut ids, &of("cyrillic"), false, &all);
        assert_eq!(ids, ["exact"]);
        choose(&mut ids, &of("exact"), false, &all);
        assert!(ids.is_empty());
    }

    #[test]
    fn a_better_one_takes_the_place() {
        let of = |id: &str| models::all(OCR).into_iter().find(|m| m.id == id).unwrap();
        let mut s = Settings::read("files.models = greek, quick\n");
        assert!(!put(&mut s, &[Change { to: of("greek"), from: None }]));
        assert!(put(&mut s, &[Change { to: of("exact"), from: Some("quick".into()) }]));
        assert_eq!(chosen(&s), ["greek", "exact"]);
    }
}
