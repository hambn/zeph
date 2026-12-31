//! Carrying out what was clicked.

use super::ControlApp;
use super::change::{key, menu_key, path_of};
use super::newer::{News, look_for_news, renew};
use super::parts::{Do, Menu, Record};
use crate::{desk, item};
use crate::{rivals, run, update};
use crate::here::setup;
use crate::prefs::{self, Kind};
use engine::{apps, clips, dirs, folders, usage};
use engine::settings::Settings;
use host::{Mods, keys as shortcuts};
use std::process::Command;
use std::time::{Duration, Instant};

impl ControlApp {
    pub(super) fn act(&mut self, d: Do) {
        self.settle();
        let harmless = matches!(d, Do::Ask(..) | Do::Go(_) | Do::Record(_) | Do::Copy(_) | Do::Open(_) | Do::Shortcuts | Do::Reset(_) | Do::ResetAll | Do::All(..));
        if desk::pretending() && !harmless {
            return self.tell("Only a picture");
        }
        match d {
            Do::Go(n) => self.go(n),
            Do::Copy(t) => {
                self.copy(t);
                self.tell("Copied");
            }
            Do::Record(id) => {
                let again = self.record.as_ref().is_some_and(|r| r.id == id);
                self.record = (!again).then(|| Record { id, held: Mods::default() });
                self.focus = None;
            }
            Do::ClearKey(id) => {
                let old = self.keys.main(&id);
                self.arrange("Clearing…", "Cleared".into(), move || key(&id, old, None));
            }
            Do::UseKey(id, c) => {
                let old = self.keys.main(&id);
                let what = item::MODES.iter().find(|m| m.id() == id).map_or("Zeph", |m| m.name);
                self.arrange("Setting it…", format!("{} opens {what} now", shortcuts::name(c)), move || key(&id, old, Some(c)));
            }
            Do::Default => {
                let on = !self.keys.is_default();
                let t = if on { format!("{} opens Zeph now", shortcuts::LOGO) } else { "Every key is back where it was".into() };
                self.arrange("Setting it…", t, move || menu_key(on));
            }
            Do::Claim(from, keys) => {
                let t = format!("{} opens Zeph now", rivals::say(&keys));
                self.arrange("Setting it…", t, move || rivals::claim(&from, &keys));
            }
            Do::GiveBack(to) => self.arrange("Giving it back…", "Given back".into(), move || rivals::give_back(&to)),
            Do::Stop(name) => self.arrange("Stopping it…", format!("{name} is stopped"), move || rivals::stop(&name)),
            Do::Allow(name) => self.arrange("Allowing it…", format!("{name} may start at login again"), move || rivals::allow(&name)),
            Do::Ask(text, yes, then) => {
                // What cannot be taken back is not what Enter does by itself.
                self.answer = false;
                self.menu = Some(Menu::Ask(text, yes, *then));
            }
            Do::Open(path) => {
                // One of ours is only there once something is in it.
                let ours = [folders::SETTINGS].iter().chain(folders::ALL).any(|k| dirs::text(&path_of(k)) == path);
                if ours && dirs::private(std::path::Path::new(&path)).is_err() {
                    return self.tell("The folder could not be made");
                }
                open(&path);
            }
            Do::Place(key, usual) => self.place(key, usual),
            Do::Create => self.create(),
            Do::Fetch => self.fetch(),
            Do::Shelve => self.shelve(),
            Do::Unshelve(word) => self.unshelve(word),
            Do::Drop(id) => self.trash(&id),
            Do::Login => {
                let on = !self.facts.login;
                if let Err(e) = login(on) {
                    self.tell(format!("That did not work: {e}"));
                }
                self.facts.login = setup::at_login();
            }
            Do::Install => self.install(),
            Do::StopJobs => {
                if !run::tell("stop-jobs") {self.tell("Launcher is not running");}
            }
            Do::Show => {
                self.want_launcher = true;
                self.soon("Opening…", 600);
            }
            Do::Quit => {
                run::tell("quit");
                self.soon("Stopping…", 300);
            }
            Do::Stay => self.stay(),
            Do::RemoveAll => {
                self.want_erase = true;
                self.want_close = true;
            }
            Do::Start => {
                run::launch("daemon", "");
                self.soon("Starting…", 600);
            }
            Do::Shortcuts => {
                if let Some(page) = desk::system().shortcut_page() {
                    execute(page);
                }
            }
            Do::ForgetCopies => {
                if !run::tell("forget copies") {
                    clips::Clips::load().clear();
                }
                self.after_forgetting();
            }
            Do::ForgetHabits => {
                if !run::tell("forget habits") {
                    usage::Usage::default().save();
                }
                self.after_forgetting();
            }
            Do::EmptyCache => {
                for e in std::fs::read_dir(dirs::cache()).into_iter().flatten().flatten() {
                    let p = e.path();
                    let _ = if e.file_type().is_ok_and(|t| t.is_dir()) { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) };
                }
                self.check_facts();
                self.tell("Emptied");
            }
            Do::Remove => self.remove(),
            Do::Check => self.check(),
            Do::Update => self.renew(),
            Do::Auto => {
                let on = !update::on(&self.set);
                if on {
                    update::soon();
                }
                self.put(update::AUTO, on.then_some("yes"));
            }
            Do::GetBest(kind) => self.get_best(kind),
            Do::GetModel(kind, id) => self.get_models(kind, &[id]),
            Do::GetRemote(kind, id) => self.get_remote(&kind, &id),
            Do::BrowseOpen(kind, id) => self.browse_open(kind, id),
            Do::BrowseBack => self.browse_back(),
            Do::BrowseCategory(cat) => self.browse_category(cat),
            Do::BrowseSearch => self.browse_search(),
            Do::BrowseClear => self.browse_clear(),
            Do::Halt => self.halt(),
            Do::UseToolModel(kind, key, id, on) => self.use_tool_model(kind, key, &id, on),
            Do::DropModel(kind, id) => self.drop_model(&kind, &id),
            Do::CheckModels => self.check_models(),
            Do::UpdateModels => self.update_models(),
            Do::CheckSource => self.check_source(),
            Do::Build => self.build(),
            Do::All(key, on) => {
                let Some(Kind::Many(of)) = prefs::pref(key).map(|p| p.kind) else { return };
                self.put(key, Some(&self.all_of(key, of, on)));
            }
            Do::Reset(keys) => {
                self.put_all(&keys.into_iter().map(|k| (k, None)).collect::<Vec<_>>());
                self.tell("Back to normal");
            }
            Do::ResetAll => self.reset_all(),
        }
    }

    /// The launcher does it a moment later; say `what` until then, and look again.
    fn soon(&mut self, what: &'static str, wait: u64) {
        self.later(what, move || {
            std::thread::sleep(Duration::from_millis(wait));
            Box::new(ControlApp::check_facts)
        });
    }

    fn install(&mut self) {
        self.later("Installing…", || {
            let ok = sys::quietly(Command::new(setup::installer()).arg("setup"));
            // The page tells next whether the launcher runs.
            let end = Instant::now() + Duration::from_secs(2);
            while ok && Settings::load().get("launcher.stay") != Some("no") && !run::waits() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(50));
            }
            Box::new(move |a: &mut ControlApp| {
                a.set = Settings::load();
                a.check_facts();
                a.check_keys();
                a.tell(if ok { "Installed" } else { "It could not be installed" });
            })
        });
    }

    /// Whether the launcher waits in the background.
    fn stay(&mut self) {
        let on = !self.facts.stay;
        self.put("launcher.stay", (!on).then_some("no"));
        // Starting at login belongs to waiting; it goes and comes with it.
        if let Err(e) = login(on) {
            if on {
                self.tell(format!("That did not work: {e}"));
            }
        }
        if on {
            run::launch("daemon", "");
        } else {
            run::tell("quit");
        }
        self.soon("Changing…", 600);
    }

    fn remove(&mut self) {
        run::tell("quit");
        self.later("Removing…", || {
            let gone = setup::remove();
            Box::new(move |a: &mut ControlApp| {
                a.check_facts();
                a.check_keys();
                a.tell(if gone { "Removed. This window can install it again, until you close it" } else { "The package was not removed" });
            })
        });
    }

    fn check(&mut self) {
        if self.busy.is_some() {
            return self.tell("One thing at a time");
        }
        self.news = News::Busy("Asking…");
        let nightly = update::nightly(&self.set);
        self.later("Asking…", move || {
            let n = match update::look(nightly) {
                Ok(Some(r)) => News::Newer(r),
                Ok(None) => News::Same,
                Err(e) => News::Failed(e),
            };
            Box::new(move |a: &mut ControlApp| a.news = if update::nightly(&a.set) == nightly { n } else { News::Unasked })
        });
    }

    fn renew(&mut self) {
        if self.busy.is_some() {
            return self.tell("One thing at a time");
        }
        let News::Newer(r) = std::mem::replace(&mut self.news, News::Busy("Fetching and installing it…")) else { return };
        self.later("Updating…", move || {
            let r = r.download().and_then(|f| setup::renew(&f, true));
            Box::new(move |a: &mut ControlApp| {
                a.news = match r {
                    Ok(()) => News::Done,
                    Err(e) => News::Failed(e),
                };
                a.check_facts();
            })
        });
    }

    fn check_source(&mut self) {
        let Some(src) = self.facts.source.clone() else { return };
        if self.busy.is_some() {
            return self.tell("One thing at a time");
        }
        self.built = News::Busy("Asking…");
        self.later("Asking…", move || {
            let n = look_for_news(&src);
            Box::new(move |a: &mut ControlApp| a.built = n)
        });
    }

    fn build(&mut self) {
        let Some(src) = self.facts.source.clone() else { return };
        if self.busy.is_some() {
            return self.tell("One thing at a time");
        }
        self.built = News::Busy("Building the new version…");
        self.later("Building…", move || {
            let r = renew(&src);
            Box::new(move |a: &mut ControlApp| {
                a.built = match r {
                    Ok(()) => News::Done,
                    Err(e) => News::Failed(e),
                };
                a.check_facts();
            })
        });
    }

    fn after_forgetting(&mut self) {
        // The launcher does it within a moment.
        self.later("Forgetting…", || {
            std::thread::sleep(Duration::from_millis(150));
            Box::new(|a: &mut ControlApp| {
                a.check_facts();
                a.tell("Forgotten");
            })
        });
    }

    /// What is off once all are turned on or off. What cannot be had here stays
    /// as it was chosen.
    pub(super) fn all_of(&self, key: &str, of: fn() -> Vec<String>, on: bool) -> String {
        let there = self.there(key, of());
        of().into_iter().filter(|n| if there.contains(n) { !on } else { prefs::off(&self.set, key, n) }).collect::<Vec<_>>().join(", ")
    }

    /// Turn one of several on or off.
    pub(super) fn part(&mut self, key: &'static str, name: &str) {
        let mut off: Vec<String> = prefs::list(&self.set, key).into_iter().map(String::from).collect();
        match off.iter().position(|o| o == name) {
            Some(i) => {
                off.remove(i);
            }
            None => off.push(name.to_string()),
        }
        self.put(key, Some(&off.join(", ")));
    }
}

/// Start at login or not, here and in the settings.
fn login(on: bool) -> Result<(), String> {
    setup::set_login(on).map_err(|e| e.to_string())?;
    rivals::wanted::keep_login(on)
}

/// Open a file, a folder or an address.
pub(super) fn open(what: &str) {
    begin(&apps::opener(what));
}

pub(super) fn execute(line: &[&str]) {
    begin(&line.iter().map(|w| w.to_string()).collect::<Vec<_>>());
}

fn begin(line: &[String]) {
    if !desk::pretending() {
        let _ = apps::start(line, "", None);
    }
}
