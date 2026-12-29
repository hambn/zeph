//! Choosing a key by pressing it.

use super::ControlApp;
use super::parts::{Do, Menu};
use crate::rivals;
use crate::here::setup;
use host::{Event, Key, Mods};
use host::keys::{self as shortcuts, Code};

impl ControlApp {
    pub(super) fn check_keys(&mut self) {
        self.installed = setup::installed();
        self.aside(|| {
            let k = rivals::look();
            Box::new(move |a: &mut ControlApp| a.keys = k)
        });
    }

    /// Change something about keys or launchers, then look again.
    pub(super) fn arrange(&mut self, what: &'static str, good: String, job: impl FnOnce() -> Result<(), String> + Send + 'static) {
        self.later(what, move || {
            let r = job();
            let k = rivals::look();
            Box::new(move |a: &mut ControlApp| {
                a.keys = k;
                match r {
                    Ok(()) => a.tell(good),
                    Err(e) => a.tell(e),
                }
            })
        });
    }

    /// The keys were pressed; see whether they are free.
    pub(super) fn chosen(&mut self, c: Code) {
        let Some(r) = self.record.take() else { return };
        self.dirty = true;
        if self.keys.of(&r.id).contains(&c) {
            return self.tell("It has that key already");
        }
        let menu = self.keys.rivals.iter().find(|r| r.panel).map(|r| r.name.clone());
        self.later("Looking…", move || {
            let owner = rivals::owner(&r.id, c);
            Box::new(move |a: &mut ControlApp| {
                let then = Do::UseKey(r.id, c);
                match owner {
                    Some(o) => {
                        let who = menu.filter(|_| rivals::same(&o, &rivals::menu())).unwrap_or_else(|| o.title().to_string());
                        a.answer = true;
                        a.menu = Some(Menu::Ask(format!("{} belongs to “{who}”. Use it for Zeph instead?", shortcuts::name(c)), "Use it", then));
                    }
                    None => a.act(then),
                }
            })
        });
    }

    /// Keys and nothing else, while one is chosen. Whether this was for that.
    pub(super) fn recorded(&mut self, e: &Event) -> bool {
        let Some(r) = &mut self.record else { return false };
        match *e {
            Event::Mods(m) => {
                let more = Mods { ctrl: m.ctrl || r.held.ctrl, shift: m.shift || r.held.shift, alt: m.alt || r.held.alt, logo: m.logo || r.held.logo };
                // One was let go, so those were all.
                if more != m {
                    match shortcuts::held(more) {
                        Some(c) => self.chosen(c),
                        None => r.held = m,
                    }
                } else {
                    r.held = more;
                }
            }
            Event::Key { key: Key::Escape, mods, .. } if mods == Mods::default() => self.record = None,
            Event::Key { key: Key::Backspace, mods, .. } if mods == Mods::default() => {
                if let Some(r) = self.record.take() {
                    self.act(Do::ClearKey(r.id));
                }
            }
            Event::Key { key, letter, mods } => match shortcuts::code(key, letter, mods) {
                Some(c) if shortcuts::in_the_way(c) => self.tell(format!("Hold {}, Ctrl or Alt along with it", shortcuts::LOGO)),
                Some(c) => self.chosen(c),
                None => {}
            },
            _ => return false,
        }
        self.dirty = true;
        true
    }
}
