//! Carrying out what was chosen.

use crate::{desk, prefs};
use crate::features::{apps, clipboard, colours, emoji, files, library, maths, playing, session, system, translate, windows};
use crate::item::*;
use crate::launcher::{App, Over};
use crate::work::{Done, Lane};
use engine::settings::Settings;
use engine::{dirs, time};
use host::{Clip, Host};

pub(crate) fn start(a: &mut App, host: &mut dyn Host, line: Vec<String>, dir: &str) {
    let token = host.focus_token();
    if desk::pretending() {
        println!("starts {line:?}");
        a.want_hide = true;
        return;
    }
    let what = line.first().map_or("", |l| dirs::name(l)).to_string();
    match engine::apps::start(&line, dir, token.as_deref()) {
        // It gets a place of its own, so that it neither counts as part of
        // the launcher nor ends with it.
        Ok(pid) => a.kit.work.run(Lane::Slow, move || {
            desk::system().own_scope(pid, &what);
            None
        }),
        Err(e) => return a.tell(format!("Could not start {what}: {e}")),
    }
    a.want_hide = true;
}

pub fn run(a: &mut App, act: Act, host: &mut dyn Host) {
    match act {
        Act::Launch(i, j) => apps::acts::launch(a, host, i, j, &[]),
        Act::Open(paths) => files::acts::open(a, host, paths),
        Act::OpenWith(i, paths) => apps::acts::launch(a, host, i, None, &paths),
        Act::Url(u) => start(a, host, engine::apps::opener(&u), ""),
        Act::Reveal(p) => files::acts::reveal(a, host, p),
        Act::Terminal(d) => {
            let t = engine::apps::terminal();
            start(a, host, vec![t[0].clone()], &d);
        }
        Act::Copy(c) => {
            host.copy(&c);
            // The desktop does not tell us of our own copies.
            a.copied(&c);
            a.clip = Some(c);
            a.want_hide = true;
        }
        Act::CopyStay(t) => {
            run(a, Act::Copy(Clip::Text(t)), host);
            a.want_hide = false;
            a.tell("Copied");
        }
        Act::Type(m, t) => a.show_text(m, &t),
        Act::Enter(m) => a.enter(m),
        Act::Browse(d) => a.browse(d),
        Act::Window(id, w) => windows::acts::window(a, host, id, w),
        Act::Confirm { ask, yes, act } => a.show_over(Over::Confirm { ask, yes, act: *act }),
        Act::Menu(v) => a.popup(v),
        Act::Trash(v) => files::acts::trash(a, v),
        Act::Forget(k) => {
            a.usage.forget(&k);
            a.usage.save();
            a.rebuild(true);
        }
        Act::Listed(key, name, add) => list(a, key, &name, add),
        Act::Say(s) => a.tell(s),
        Act::Learn(m) => a.learn(m),
        // In a terminal, the window stays when the command is done, with the
        // user's shell in it.
        Act::Shell(line, shown) => start(a, host, engine::apps::shell(&line, shown), &dirs::home().to_string_lossy()),
        Act::EmptyTrash => files::acts::empty_trash(a),
        Act::Shelve(word, text) => library::acts::shelve(a, word, text),
        Act::Name(text) => library::acts::name(a, text),
        Act::Settings(page) => {
            let mut line = vec![desk::program(), "settings".to_string()];
            line.extend((!page.is_empty()).then_some(page));
            start(a, host, line, "");
        }
        Act::Extend(id, what) => a.extend(&id, what),
        Act::Play(url, word) => ask(a, move || match engine::net::picture(&url) {
            Some(f) => desk::system().play(&f),
            None if desk::system().speaks() => desk::system().speak("en", &word),
            None => Err("the recording could not be fetched".into()),
        }),
        Act::Shift(m) => {
            a.features.convert.shift = m;
            a.rebuild(true);
        }
        Act::PickFrom | Act::PickTo => translate::acts::choose(a, matches!(act, Act::PickTo)),
        Act::From(l) => translate::acts::from(a, l),
        Act::To(l) => translate::acts::to(a, l),
        Act::SwapWords => translate::acts::swap(a),
        Act::Speak(l, t) => ask(a, move || desk::system().speak(l, &t)),
        Act::Session(s) => session::acts::power(a, s),
        Act::CopyClip(id) => clipboard::acts::copy(a, host, id),
        Act::ClipDrop(id) => clipboard::acts::delete(a, id),
        Act::ClipPin(id) => clipboard::acts::pin(a, id),
        Act::ClipClear => clipboard::acts::clear(a),
        Act::Filter(f) => a.filter(f),
        Act::NoFilters => {
            a.filters.clear();
            a.changed();
        }
        Act::Media(id, what) => playing::acts::media(a, id, what),
        Act::Sound(stream, now, what) => playing::acts::sound(a, stream, now, what),
        Act::Kill(ids, force) => system::acts::end(a, &ids, force),
        Act::Fetch(m, t) => a.fetch(m, t),
        Act::Translate(from, to, t) => a.translate(from, to, t),
        Act::Brightness(v) => system::acts::brightness(a, v),
        Act::Panel(i) => start(a, host, a.features.system.panels.get(i).map(|p| p.line.clone()).unwrap_or_default(), ""),
        Act::Pick => colours::acts::pick(a),
        Act::Compare(c) => colours::acts::compare(a, c),
        Act::Swap(c) => colours::acts::swap(a, c),
        Act::Tone(t) => emoji::acts::tone(a, t),
        Act::Keep(asked, copy, on) => maths::acts::keep(a, host, asked, copy, on),
        Act::ForgetColor(c) => colours::acts::forget(a, c),
        Act::ForgetSum(s) => maths::acts::forget(a, s),
        Act::Zoom(way) => maths::drawing::zoom(a, way),
        Act::CopyGraph(q) => maths::acts::copy_graph(a, host, q),
    }
}

/// Put a name on one of the lists in the settings, or take it off.
fn list(a: &mut App, key: &'static str, name: &str, add: bool) {
    a.set = Settings::load();
    let mut names: Vec<&str> = prefs::list(&a.set, key).into_iter().filter(|n| !n.eq_ignore_ascii_case(name)).collect();
    names.extend(add.then_some(name));
    let names = names.join(", ");
    a.set.set(key, Some(names.as_str()).filter(|v| !v.is_empty()));
    let kept = a.set.save();
    a.rebuild(true);
    a.tell(match kept {
        Err(e) => format!("The settings could not be kept: {e}"),
        Ok(_) if add && key == "home.never" => format!("“{name}” stays off the first page"),
        Ok(_) if add => format!("“{name}” comes first now"),
        Ok(_) => "Back to normal".into(),
    });
}

/// Have the desktop do something that may take a moment, and say if it fails.
pub(crate) fn ask(a: &mut App, f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    a.kit.work.run(Lane::Slow, move || {
        let r = f();
        Some(Box::new(move |a: &mut App| {
            if let Err(e) = r {
                a.tell(format!("That did not work: {e}"));
            }
            if matches!(a.mode, Mode::Playing | Mode::Home) {
                a.ask_players();
            }
        }) as Done)
    });
}

impl App {
    /// Do the selected thing's action number `i`.
    pub fn run(&mut self, i: usize, host: &mut dyn Host) {
        let Some(a) = self.details.as_ref().and_then(|d| d.acts.get(i)).cloned() else { return };
        let row = self.rows.get(self.sel);
        let opens = matches!(a.act, Act::Launch(..) | Act::Open(_) | Act::OpenWith(..) | Act::Url(_) | Act::Enter(_) | Act::Browse(_) | Act::Panel(_));
        let emoji = i == 0 && matches!(row.map(|r| &r.what), Some(What::Emoji(_)));
        let inside = self.browser.as_ref().is_some_and(|b| b.focus);
        if let Some(r) = row.filter(|r| (opens || emoji) && !r.id.is_empty() && !inside) {
            // The emoji used often are listed twice, the first time with a mark.
            self.used(r.id.trim_end_matches('+').to_string());
        }
        run(self, a.act, host);
    }

    /// Remember that something was used, and what it was used after.
    fn used(&mut self, id: String) {
        let (now, hour) = (time::now(), time::Local::now().hour);
        self.usage.add(&id, now, hour);
        if let Some((before, at)) = self.last_used.replace((id.clone(), now))
            && before != id && now.saturating_sub(at) < 900 {
                self.usage.add(&format!("next:{before}\u{1}{id}"), now, hour);
            }
        self.usage.save();
    }
}
