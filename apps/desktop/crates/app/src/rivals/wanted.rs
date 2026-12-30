//! Keys and the start at login, as the files of the settings have them. The
//! desktop keeps these itself, so what was last asked of it is written down:
//! only a file that says something else is acted on, and a key that was changed
//! in the settings of the desktop stays that way.

use super::OPEN;
use super::keys::{change, ids, make_default, shown};
use crate::desk::pretending;
use crate::here::setup;
use engine::dirs;
use engine::settings::Settings;
use host::keys::{Code, name, parse};
use std::path::PathBuf;

/// How the keys begin: `keys.open`, `keys.files` and so on.
pub const KEYS: &str = "keys.";
pub const LOGIN: &str = "launcher.login";
/// Whether the key with the logo opens Zeph.
pub const LOGO: &str = "keys.menu";

type Wants = Vec<(String, String)>;

fn record() -> PathBuf {
    dirs::state().join("applied")
}

/// What an action is called in the settings.
pub fn key_of(id: &str) -> String {
    format!("{KEYS}{}", if id == OPEN { "open" } else { id })
}

/// Everything that can be set so.
pub fn all() -> impl Iterator<Item = String> {
    ids().map(|id| key_of(&id)).chain([LOGO, LOGIN].map(String::from))
}

fn wants(s: &Settings) -> Wants {
    all().filter_map(|k| s.get(&k).map(|v| (k.clone(), v.to_string()))).collect()
}

fn applied() -> Wants {
    let t = std::fs::read_to_string(record()).unwrap_or_default();
    t.lines().filter_map(|l| l.split_once('\t')).map(|(k, v)| (k.into(), v.into())).collect()
}

fn write(v: &Wants) {
    let t: String = v.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
    let _ = if v.is_empty() { std::fs::remove_file(record()) } else { dirs::write(&record(), t.as_bytes()) };
}

fn of<'a>(v: &'a Wants, key: &str) -> Option<&'a str> {
    v.iter().find(|x| x.0 == key).map(|x| x.1.as_str())
}

fn put(v: &mut Wants, key: &str, value: Option<&str>) {
    v.retain(|x| x.0 != key);
    v.extend(value.map(|t| (key.to_string(), t.to_string())));
}

/// Have the desktop do what the files say now, if they say something new.
pub fn follow(s: &Settings) {
    if pretending() || s.wrong().is_some() {
        return;
    }
    let (want, had) = (wants(s), applied());
    if want == had || !setup::installed() {
        return;
    }
    let _ = std::thread::Builder::new().name("keys".into()).spawn(move || {
        let mut now = had.clone();
        for k in all() {
            let (new, old) = (of(&want, &k), of(&had, &k));
            if new == old {
                continue;
            }
            match ask(&k, old, new) {
                Ok(()) => put(&mut now, &k, new),
                Err(e) => eprintln!("zeph: {k}: {e}"),
            }
        }
        // In the order of `wants`, to be the same as it next time.
        now.sort_by_key(|x| all().position(|k| k == x.0));
        write(&now);
    });
}

fn is_yes(v: &str) -> bool {
    v == "yes"
}

fn ask(key: &str, old: Option<&str>, new: Option<&str>) -> Result<(), String> {
    match (key, new) {
        // What is no longer said is let be.
        (LOGIN, None) => Ok(()),
        (LOGIN, Some(v)) if is_yes(v) == setup::at_login() => Ok(()),
        (LOGIN, Some(v)) => setup::set_login(is_yes(v)).map_err(|e| e.to_string()),
        (LOGO, v) => make_default(v.is_some_and(is_yes)),
        _ => {
            let id = ids().find(|id| key_of(id) == key).ok_or("there is no such tool")?;
            let code = |v: &str| parse(v).ok_or(format!("“{v}” is no key"));
            match new.filter(|v| !v.is_empty()) {
                Some(v) => change(&id, shown(&id)?, Some(code(v)?)),
                // Without a key that opens it nobody could get in.
                None if id == OPEN => Ok(()),
                None => match old.and_then(parse) {
                    Some(c) => change(&id, Some(c), None),
                    None => Ok(()),
                },
            }
        }
    }
}

/// Write down in the settings what was just done.
fn keep(key: &str, value: Option<&str>) -> Result<(), String> {
    let mut s = Settings::load();
    s.set(key, value);
    s.save().map_err(|e| format!("Done, but the settings could not be kept: {e}"))?;
    let mut now = applied();
    put(&mut now, key, value);
    now.sort_by_key(|x| all().position(|k| k == x.0));
    write(&now);
    Ok(())
}

pub fn keep_key(id: &str, c: Option<Code>) -> Result<(), String> {
    keep(&key_of(id), c.map(name).as_deref())
}

pub fn keep_menu(on: bool) -> Result<(), String> {
    keep(LOGO, on.then_some("yes"))
}

pub fn keep_login(on: bool) -> Result<(), String> {
    keep(LOGIN, Some(if on { "yes" } else { "no" }))
}
