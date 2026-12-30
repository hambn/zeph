//! Keys taken from other launchers and given back. What is taken is written
//! down, so that it can be returned.

use super::{OPEN, say};
use crate::desk::{self, pretending};
use crate::item::{MODES, Mode};
use crate::here::rivals::{menu, runner};
use crate::here::setup;
use engine::dirs;
use host::keys::{Action, Code, META_ALONE, Shortcuts};
use std::path::PathBuf;

pub fn ours(id: &str) -> Action {
    let name = MODES.iter().find(|m| m.id() == id).map_or("Zeph", |m| m.name);
    Action { program: "zeph.desktop".into(), action: id.into(), program_name: "Zeph Launcher".into(), action_name: name.into() }
}

fn is_ours(a: &Action) -> bool {
    a.program == "zeph.desktop"
}

fn command(id: &str) -> String {
    let p = setup::home_of_program();
    if id == OPEN { format!("{} toggle", p.display()) } else { format!("{} show {id}", p.display()) }
}

fn set(sc: &mut dyn Shortcuts, a: &Action, keys: &[Code]) -> Result<(), String> {
    sc.set(a, keys, &command(&a.action))
}

pub(super) fn ids() -> impl Iterator<Item = String> {
    std::iter::once(OPEN.to_string()).chain(MODES.iter().filter(|m| !matches!(m.mode, Mode::Home | Mode::Help)).map(|m| m.id()))
}

fn record() -> PathBuf {
    dirs::state().join("keys-taken")
}

pub(super) fn taken() -> Vec<(Action, Code)> {
    parse(&std::fs::read_to_string(record()).unwrap_or_default())
}

pub(super) fn parse(t: &str) -> Vec<(Action, Code)> {
    t.lines()
        .filter_map(|l| {
            let mut p = l.split('\t').map(String::from);
            let (program, action, program_name, action_name) = (p.next()?, p.next()?, p.next()?, p.next()?);
            Some((Action { program, action, program_name, action_name }, p.next()?.parse().ok()?))
        })
        .collect()
}

fn write(v: &[(Action, Code)]) -> Result<(), String> {
    if v.is_empty() {
        let _ = std::fs::remove_file(record());
        return Ok(());
    }
    let t: String = v.iter().map(|(a, c)| format!("{}\t{}\t{}\t{}\t{c}\n", a.program, a.action, a.program_name, a.action_name)).collect();
    dirs::write(&record(), t.as_bytes()).map_err(|e| format!("It could not be written down: {e}"))
}

pub fn same(a: &Action, b: &Action) -> bool {
    a.program == b.program && a.action == b.action
}

/// Free a key. Written down before it is done, so that nothing gets lost.
fn take(sc: &mut dyn Shortcuts, from: &Action, c: Code) -> Result<(), String> {
    if !is_ours(from) {
        let mut v = taken();
        v.retain(|t| t.1 != c);
        v.push((from.clone(), c));
        write(&v)?;
    }
    let rest: Vec<Code> = sc.keys(from).into_iter().filter(|k| *k != c).collect();
    set(sc, from, &rest)
}

/// Give back every taken key that `which` picks. What a program refuses stays
/// written down, and keeps no other key from going back.
pub(super) fn back(sc: &mut dyn Shortcuts, which: impl Fn(&Action, Code) -> bool) -> Result<(), String> {
    let (go, mut stay): (Vec<_>, Vec<_>) = taken().into_iter().partition(|t| which(&t.0, t.1));
    if go.is_empty() {
        return Ok(());
    }
    let (refused, why) = hand_over(sc, go);
    stay.extend(refused);
    write(&stay)?;
    if why.is_empty() { Ok(()) } else { Err(why.join("; ")) }
}

/// Give keys to the ones they came from: those that were refused, and why.
fn hand_over(sc: &mut dyn Shortcuts, keys: Vec<(Action, Code)>) -> (Vec<(Action, Code)>, Vec<String>) {
    let (mut refused, mut why) = (Vec::new(), Vec::new());
    for (to, c) in keys {
        if let Err(e) = hand(sc, &to, c) {
            why.push(format!("{} did not get {} back: {e}", to.title(), say(&[c])));
            refused.push((to, c));
        }
    }
    (refused, why)
}

/// Give one key to the one it came from, if nobody else took it since.
fn hand(sc: &mut dyn Shortcuts, to: &Action, c: Code) -> Result<(), String> {
    if let Some(now) = sc.owner(c).filter(is_ours) {
        let rest: Vec<Code> = sc.keys(&now).into_iter().filter(|k| *k != c).collect();
        set(sc, &now, &rest)?;
    }
    if sc.owner(c).is_none() {
        let mut keys = sc.keys(to);
        // Meta comes first, where it was.
        if c == META_ALONE { keys.insert(0, c) } else { keys.push(c) }
        set(sc, to, &keys)?;
    }
    Ok(())
}

pub(super) fn service() -> Result<Box<dyn Shortcuts>, String> {
    if pretending() {
        return Err("Not while pretending".into());
    }
    desk::system().shortcuts().ok_or("This desktop does not let programs set shortcuts".into())
}

/// Who has a key, if not this action itself.
pub fn owner(id: &str, c: Code) -> Option<Action> {
    let me = ours(id);
    service().ok()?.owner(c).filter(|o| !same(o, &me))
}

/// The key of an action that the settings show.
pub(super) fn shown(id: &str) -> Result<Option<Code>, String> {
    let all = service()?.keys(&ours(id));
    Ok(main(&all, &taken().iter().map(|t| t.1).collect::<Vec<_>>()))
}

/// One that nobody else had before anything that goes back to another, and
/// never the one of the menu.
pub(super) fn main(all: &[Code], taken: &[Code]) -> Option<Code> {
    let of = || all.iter().copied().filter(|c| *c != META_ALONE);
    of().find(|c| !taken.contains(c)).or_else(|| of().next())
}

/// Put one key in the place of another, taking it from whoever has it.
pub fn change(id: &str, old: Option<Code>, new: Option<Code>) -> Result<(), String> {
    let mut sc = service()?;
    if new.is_some_and(|c| host::keys::only_held(c)) && !sc.takes_held() {
        return Err("This desktop needs another key along with those".into());
    }
    let me = ours(id);
    if let Some(o) = new.and_then(|c| sc.owner(c)).filter(|o| !same(o, &me)) {
        take(&mut *sc, &o, new.unwrap_or_default())?;
    }
    let mut keys = sc.keys(&me);
    let at = keys.iter().position(|k| Some(*k) == old).unwrap_or(0);
    keys.retain(|k| Some(*k) != old && Some(*k) != new);
    if let Some(c) = new {
        keys.insert(at.min(keys.len()), c);
    }
    set(&mut *sc, &me, &keys)?;
    match old {
        Some(c) if old != new => back(&mut *sc, |_, k| k == c),
        _ => Ok(()),
    }
}

/// Take over every key of a program that was this one under another name.
#[cfg(target_os = "linux")]
pub fn inherit(program: &str) -> Result<(), String> {
    let mut sc = service()?;
    let mut why = Vec::new();
    for me in ids().map(|id| ours(&id)) {
        let old = Action { program: program.into(), ..me.clone() };
        let keys = sc.keys(&old);
        if keys.is_empty() {
            continue;
        }
        sc.forget(&old);
        let mut all = sc.keys(&me);
        all.extend(keys.iter().filter(|c| !all.contains(c)).copied().collect::<Vec<_>>());
        if let Err(e) = set(&mut *sc, &me, &all) {
            why.push(format!("{} did not get {}: {e}", me.title(), say(&keys)));
        }
    }
    if why.is_empty() { Ok(()) } else { Err(why.join("; ")) }
}

/// Take these keys for opening Zeph.
pub fn claim(from: &Action, keys: &[Code]) -> Result<(), String> {
    let mut sc = service()?;
    for c in keys {
        take(&mut *sc, from, *c)?;
    }
    let me = ours(OPEN);
    let mut all = sc.keys(&me);
    all.extend(keys.iter().filter(|c| !all.contains(c)).copied().collect::<Vec<_>>());
    set(&mut *sc, &me, &all)
}

pub fn give_back(to: &Action) -> Result<(), String> {
    back(&mut *service()?, |a, _| same(a, to))
}

/// Open Zeph with the keys of the menu and the search of the desktop, or no
/// longer.
pub fn make_default(on: bool) -> Result<(), String> {
    let mut sc = service()?;
    if !on {
        let given = back(&mut *sc, |a, c| same(a, &menu()) || same(a, &runner()) || c == META_ALONE);
        // Nobody had it before.
        let left: Vec<Code> = sc.keys(&ours(OPEN)).into_iter().filter(|c| *c != META_ALONE).collect();
        return given.and(set(&mut *sc, &ours(OPEN), &left));
    }
    match sc.owner(META_ALONE) {
        Some(o) if same(&o, &ours(OPEN)) => {}
        o => claim(&o.unwrap_or_else(menu), &[META_ALONE])?,
    }
    let k = sc.keys(&runner());
    if k.is_empty() { Ok(()) } else { claim(&runner(), &k) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use host::keys::{ALT, LOGO, META};

    /// A desktop on which the menu takes no keys.
    struct Fake(Vec<(Action, Vec<Code>)>);

    impl Shortcuts for Fake {
        fn desktop(&self) -> &'static str {
            "Fake"
        }

        fn keys(&mut self, a: &Action) -> Vec<Code> {
            self.0.iter().find(|x| same(&x.0, a)).map(|x| x.1.clone()).unwrap_or_default()
        }

        fn owner(&mut self, c: Code) -> Option<Action> {
            self.0.iter().find(|x| x.1.contains(&c)).map(|x| x.0.clone())
        }

        fn set(&mut self, a: &Action, keys: &[Code], _run: &str) -> Result<(), String> {
            if same(a, &menu()) {
                return Err("no".into());
            }
            self.0.retain(|x| !same(&x.0, a));
            self.0.push((a.clone(), keys.to_vec()));
            Ok(())
        }
    }

    #[test]
    fn one_refusal_stops_no_other_key() {
        let (space, f2, own) = (ALT | 0x20, ALT | 0x0100_0031, META | 0x20);
        let mut sc = Fake(vec![(ours(OPEN), vec![META_ALONE, space, f2, own])]);
        let (refused, why) = hand_over(&mut sc, vec![(menu(), META_ALONE), (runner(), space), (runner(), f2)]);
        assert_eq!(refused, [(menu(), META_ALONE)]);
        assert_eq!(why, [format!("{} did not get {LOGO} back: no", menu().title())]);
        assert_eq!((sc.keys(&runner()), sc.keys(&ours(OPEN))), (vec![space, f2], vec![own]));
    }
}
