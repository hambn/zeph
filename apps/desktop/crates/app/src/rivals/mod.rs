//! The keys that open Zeph from anywhere, and the other launchers that
//! have some of them or wait in the background. What is taken from another is
//! written down, so that it can be given back.

mod keys;
pub use keys::{change, claim, give_back, make_default, ours, owner, same};
#[cfg(target_os = "linux")]
pub use keys::inherit;
pub use crate::here::rivals::{DEFAULT, PANEL, allow, line, menu, stop};

use crate::desk::{self, pretending};
use crate::here::rivals::{PROGRAMS, Starts, built_in, sample};
use host::keys::{Action, Code, META, META_ALONE};
use keys::{back, ids, taken};

/// The name of the key that opens Zeph itself, beside those of features.
pub const OPEN: &str = "_launch";

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Desk {
    Kde,
    Gnome,
    Windows,
    /// Shortcuts stand in a file of the user's own.
    #[default]
    Other,
}

impl Desk {
    /// Whether Zeph can have the keys of its menu and its search.
    pub fn gives_its_keys(self) -> bool {
        matches!(self, Desk::Kde | Desk::Windows)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rival {
    pub name: String,
    /// What its keys belong to, when the desktop knows.
    pub action: Option<Action>,
    pub keys: Vec<Code>,
    /// Keys it had, which Zeph has now.
    pub taken: Vec<Code>,
    /// Memory it uses, while it runs.
    pub bytes: Option<u64>,
    pub pids: Vec<i32>,
    pub login: bool,
    /// Kept from starting at login.
    pub stopped: bool,
    /// Part of the panel, not a program.
    pub panel: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Keys {
    pub desk: Desk,
    /// The keys of each feature, and those that open Zeph.
    pub ours: Vec<(String, Vec<Code>)>,
    pub taken: Vec<Code>,
    pub rivals: Vec<Rival>,
    /// Whether this was looked up at all.
    pub known: bool,
}

impl Keys {
    pub fn of(&self, id: &str) -> &[Code] {
        self.ours.iter().find(|o| o.0 == id).map_or(&[], |o| &o.1)
    }

    /// The key to show and change: one that nobody else had before anything
    /// that goes back to another, and never the one of the menu.
    pub fn main(&self, id: &str) -> Option<Code> {
        let of = || self.of(id).iter().copied().filter(|c| *c != META_ALONE);
        of().find(|c| !self.taken.contains(c)).or_else(|| of().next())
    }

    pub fn is_default(&self) -> bool {
        self.of(OPEN).contains(&META_ALONE)
    }
}

/// The desktop, by what its service for keys is called. A picture shows the
/// one that gives its keys away.
fn here_desk(name: Option<&str>) -> Desk {
    match name {
        Some("KDE") => Desk::Kde,
        Some("GNOME") => Desk::Gnome,
        Some("Windows") => Desk::Windows,
        _ if !pretending() => Desk::Other,
        _ if cfg!(windows) => Desk::Windows,
        _ => Desk::Kde,
    }
}

pub fn look() -> Keys {
    if pretending() {
        return Keys {
            desk: here_desk(None),
            ours: vec![(OPEN.into(), vec![META | 0x0100_0021]), ("clipboard".into(), vec![META | 'V' as Code])],
            rivals: sample(),
            known: true,
            ..Keys::default()
        };
    }
    let sc = desk::system().shortcuts();
    let desk = here_desk(sc.as_ref().map(|s| s.desktop()));
    let had = taken();
    let mut k = Keys { desk, taken: had.iter().map(|t| t.1).collect(), known: true, ..Keys::default() };
    let had_of = |a: &Action| had.iter().filter(|t| same(&t.0, a)).map(|t| t.1).collect::<Vec<_>>();
    if let Some(mut sc) = sc {
        k.ours = ids().map(|id| (id.clone(), sc.keys(&ours(&id)))).collect();
        for (name, action, panel) in built_in(desk) {
            let (keys, taken) = (sc.keys(&action), had_of(&action));
            if panel || !keys.is_empty() || !taken.is_empty() {
                k.rivals.push(Rival { name, action: Some(action), keys, taken, panel, ..Rival::default() });
            }
        }
    }
    let runs = desk::system().processes();
    let starts = Starts::read();
    for (name, all) in PROGRAMS {
        let ours: Vec<_> = runs.iter().filter(|r| all.contains(&r.0.as_str())).collect();
        let bytes = ours.iter().map(|r| r.2).reduce(|a, b| a + b);
        let pids: Vec<i32> = ours.iter().flat_map(|r| r.1.iter().copied()).collect();
        let (login, stopped) = starts.of(all);
        match k.rivals.iter_mut().find(|r| r.name == *name) {
            Some(r) => (r.bytes, r.pids, r.login, r.stopped) = (bytes, pids, login, stopped),
            None if bytes.is_some() || login || stopped => k.rivals.push(Rival { name: name.to_string(), bytes, pids, login, stopped, ..Rival::default() }),
            None => {}
        }
    }
    k
}

/// Leave everything as it was found.
pub fn undo() {
    if pretending() {
        return;
    }
    if let Some(mut sc) = desk::system().shortcuts() {
        if let Err(e) = back(&mut *sc, |_, _| true) {
            eprintln!("zeph: {e}");
        }
        for id in ids() {
            if !sc.keys(&ours(&id)).is_empty() {
                sc.forget(&ours(&id));
            }
        }
    }
    for (name, _) in PROGRAMS {
        let _ = allow(name);
    }
}

/// Keys as a sentence: `Meta, Alt+Space and Search`.
pub fn say(v: &[Code]) -> String {
    let n: Vec<String> = v.iter().map(|c| host::keys::name(*c)).collect();
    match n.split_last() {
        Some((l, [])) => l.clone(),
        Some((l, f)) => format!("{} and {l}", f.join(", ")),
        None => "no key".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::keys::parse;
    use host::keys::{ALT, CTRL, LOGO};

    #[test]
    fn remembers_keys() {
        let t = "plasmashell\tactivate application launcher\tplasmashell\tActivate\t16777250\nbroken\n";
        let v = parse(t);
        assert_eq!((v.len(), v[0].1, v[0].0.title()), (1, META_ALONE, "Activate"));
        assert_eq!(say(&[META_ALONE, ALT | 0x20, CTRL | ALT | 0x4b]), format!("{LOGO}, Alt+Space and Ctrl+Alt+K"));
        let k = Keys { ours: vec![(OPEN.into(), vec![META_ALONE, META | 0x20])], taken: vec![META_ALONE], ..Keys::default() };
        assert_eq!((k.main(OPEN), k.is_default(), k.main("apps")), (Some(META | 0x20), true, None));
        // A chosen key that was somebody's is shown all the same.
        let k = Keys { ours: vec![("clipboard".into(), vec![META | 0x56])], taken: vec![META | 0x56], ..Keys::default() };
        assert_eq!(k.main("clipboard"), Some(META | 0x56));
    }
}
