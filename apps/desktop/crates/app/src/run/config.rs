//! `zeph config`: everything that can be set, as a file of settings that is
//! ready to be used.

use crate::item::MODES;
use crate::prefs::{self, Kind, Pref};
use crate::rivals::wanted;
use crate::update;
use engine::extend;
use engine::settings::{self, Settings, quoted, written};
use std::fmt::Write;

/// "a", "b" or "c".
fn any_of(v: &[String]) -> String {
    let all: Vec<String> = v.iter().map(|t| written(t, false)).collect();
    match &all[..] {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} or {last}", most.join(", ")),
    }
}

/// What a setting can be.
fn can_be(p: &Pref) -> String {
    match p.kind {
        Kind::Switch => String::new(),
        Kind::Choice(c) => any_of(&c.iter().map(|t| t.to_string()).collect::<Vec<_>>()),
        Kind::Found(_) => format!("{} or a name", quoted(p.normal)),
        Kind::Many(of) => format!("Those that are off, of {}", any_of(&of()).replace(" or ", " and ")),
        Kind::Text(hint) => format!("Such as {}", written(hint, prefs::is_list(p.key))),
    }
}

struct Out {
    text: String,
    group: String,
}

impl Out {
    fn group(&mut self, name: &str, about: &str) {
        self.end();
        self.group = name.into();
        let _ = write!(self.text, "\n  // {about}\n  {}: {{\n", quoted(name));
    }

    fn end(&mut self) {
        if !std::mem::take(&mut self.group).is_empty() {
            self.text += "  },\n";
        }
    }

    fn line(&mut self, key: &str, notes: &[&str], value: &str) {
        for n in notes.iter().filter(|n| !n.is_empty()) {
            let _ = writeln!(self.text, "    // {n}");
        }
        let name = key.strip_prefix(&self.group).unwrap_or(key).trim_start_matches('.');
        let _ = writeln!(self.text, "    {}: {},", quoted(name), value);
    }

    /// Something that is not set now.
    fn hint(&mut self, key: &str, notes: &[&str], value: &str) {
        let from = self.text.len();
        self.line(key, notes, value);
        let at = self.text[from..].trim_end().rfind('\n').map_or(from, |i| from + i + 1);
        self.text.insert_str(at + 4, "// ");
    }

    fn pref(&mut self, s: &Settings, p: &Pref) {
        let v = written(prefs::get(s, p.key), prefs::is_list(p.key));
        self.line(p.key, &[&format!("{}. {}", p.name, p.about), &can_be(p)], &v);
    }
}

pub fn all(s: &Settings) -> String {
    let mut o = Out { text: "// Everything that can be set in Zeph, as it is now. Put what you want of it in\n".into(), group: String::new() };
    let _ = writeln!(o.text, "// {}/settings.jsonc, or in as many .json and .jsonc files there as\n// you like: what a later one says counts, by name. What you leave out stays\n// as it comes.\n{{", engine::dirs::short(&settings::folder().to_string_lossy()));
    let yes = |b: bool| if b { "true" } else { "false" };
    for page in prefs::pages() {
        let Some(name) = page.prefs.first().map(|p| p.key.split('.').next().unwrap_or("")) else { continue };
        o.group(name, &format!("{}: {}", page.name, page.about));
        if let Some(m) = page.mode.and_then(|m| m.about()) {
            let k = prefs::switch(m);
            o.line(&k, &["Whether there is this tool at all"], yes(prefs::on(s, &k)));
        }
        page.prefs.iter().for_each(|p| o.pref(s, p));
        if let Some(p) = prefs::pref(&format!("{name}.models")) {
            o.pref(s, p);
        }
    }
    o.group("keys", "Keys that work anywhere, such as \"Meta+Space\", \"Ctrl+Alt+F\" or \"F9\"");
    for k in wanted::all().filter(|k| k.starts_with(wanted::KEYS)) {
        let tool = MODES.iter().find(|m| wanted::key_of(&m.id()) == k);
        let what = tool.map_or("Zeph", |m| m.name);
        let sample = match tool {
            _ if k == wanted::LOGO => "true".into(),
            Some(m) => format!("\"Meta+{}\"", m.key.to_ascii_uppercase()),
            None => "\"Meta+Space\"".into(),
        };
        let what = if k == wanted::LOGO { "Whether Meta or Win alone opens Zeph, in place of the desktop's menu".into() } else { format!("Opens {what}") };
        match s.get(&k) {
            Some(v) => o.line(&k, &[&what], &written(v, false)),
            None => o.hint(&k, &[&what], &sample),
        }
    }
    o.group("launcher", "The launcher that waits in the background");
    o.line("launcher.stay", &["Whether it waits there, to open at once"], yes(s.get("launcher.stay") != Some("no")));
    let login = "Whether it starts at login";
    match s.get(wanted::LOGIN) {
        Some(v) => o.line(wanted::LOGIN, &[login], &written(v, false)),
        None => o.hint(wanted::LOGIN, &[login], "true"),
    }
    o.group("update", "Updates");
    o.line(update::AUTO, &["Whether newer versions are put in place by themselves"], yes(update::on(s)));
    let general = |start: &str| prefs::all().filter(move |p| p.key.starts_with(start)).collect::<Vec<_>>();
    general("update.").iter().for_each(|p| o.pref(s, p));
    o.group("models", "Local machine learning models");
    general("models.").iter().for_each(|p| o.pref(s, p));
    o.group("tts", "Local neural text-to-speech voice");
    general("tts.").iter().for_each(|p| o.pref(s, p));
    o.group("browse", "Model Marketplace preferences");
    general("browse.").iter().for_each(|p| o.pref(s, p));
    o.group("memory", "Memory limits while closed and while open");
    general("memory.").iter().for_each(|p| o.pref(s, p));
    o.group("folders", "Where the folders of Zeph are. A change counts from the next start of the launcher");
    general("folders.").iter().for_each(|p| o.pref(s, p));
    let found = extend::all().0;
    if !found.is_empty() {
        o.group("ext", "Extensions, by the names of their folders");
        for e in found {
            let k = prefs::extension(&e.id);
            o.line(&k, &[&e.name], yes(prefs::on(s, &k)));
        }
    }
    o.group("saved", "Your library: a word, and the link or text it stands for");
    let kept = engine::library::of(s);
    for k in &kept {
        o.line(&k.word, &[], &quoted(&k.text));
    }
    if kept.is_empty() {
        o.hint("mail", &[], "\"me@example.org\"");
    }
    o.end();
    o.text += "}\n";
    o.text.replacen("{\n\n", "{\n", 1)
}

/// The files there are, and what is wrong with them.
pub fn files(s: &Settings) -> String {
    let dir = settings::folder();
    let mut t: String = s.files().iter().map(|f| format!("{}\n", dir.join(f).display())).collect();
    if t.is_empty() {
        t = format!("{}\n", dir.join("settings.jsonc").display());
    }
    if let Some(w) = s.wrong() {
        let _ = writeln!(t, "There is a mistake in {w}");
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What it prints can be read again, and says the same.
    #[test]
    fn prints_what_can_be_used() {
        let s = Settings::read("look.theme = Midnight\nweb.on = no\nhome.first = Firefox, ~/a\nkeys.files = Meta+E\nupdate.auto = no\nhome.buttons = Lock\nsaved.a.b = one\\two \"three\"\n");
        let t = all(&s);
        let again = Settings::of(&t);
        assert_eq!(again.wrong(), None, "{t}");
        for (k, v) in s.below("") {
            assert_eq!(again.get(k), Some(v), "{k}");
        }
        for p in prefs::all() {
            assert_eq!(again.get(p.key).unwrap_or(p.normal), prefs::get(&s, p.key), "{}", p.key);
            assert!(t.contains(p.name), "{}", p.name);
        }
    }
}
