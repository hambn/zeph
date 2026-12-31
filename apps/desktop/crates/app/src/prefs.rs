//! Everything that can be chosen, and what is done when nothing was.

use crate::{desk, tools};
use crate::item::{About, MODES, Mode};
use crate::launcher::{home, resume};
use crate::ui::glyphs::Glyph;
use crate::ui::skin;
use engine::settings::Settings;
use paint::canvas::Color;

/// How a setting is chosen.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Switch,
    /// One of these.
    Choice(&'static [&'static str]),
    /// One of those that are found on this computer, after "Automatic".
    Found(fn() -> Vec<String>),
    /// Any of these, kept as a list with commas; what is kept is what is off.
    Many(fn() -> Vec<String>),
    /// A line of text, and what to say while it is empty.
    Text(&'static str),
}

#[derive(Debug)]
pub struct Pref {
    pub key: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub kind: Kind,
    /// "yes" and "no" for switches.
    pub normal: &'static str,
}

/// A page of the settings window.
pub struct Page {
    pub name: &'static str,
    pub glyph: Glyph,
    pub color: Color,
    pub about: &'static str,
    pub mode: Option<Mode>,
    pub prefs: Vec<&'static Pref>,
}

impl Page {
    /// Every key in the settings that belongs to it.
    pub fn keys(&self) -> Vec<String> {
        self.mode.and_then(|m| m.about()).map(switch).into_iter().chain(self.prefs.iter().map(|p| p.key.to_string())).collect()
    }
}

fn kinds() -> Vec<String> {
    ["Applications", "Files", "Folders", "System Settings"].map(String::from).into()
}

fn moments() -> Vec<String> {
    ["What is playing", "What was copied", "Downloads", "Things to try"].map(String::from).into()
}

macro_rules! prefs {
    ($($key:literal $name:literal $about:literal $kind:expr, $normal:literal;)*) => {
        &[$(Pref { key: $key, name: $name, about: $about, kind: $kind, normal: $normal }),*]
    };
}
use Kind::*;
pub(crate) use prefs;

pub const ACCENTS: &[&str] = &[
    "Desktop", "Blue", "Sky", "Teal", "Green", "Lime", "Yellow", "Orange", "Red", "Rose", "Pink", "Magenta", "Purple", "Indigo", "Brown", "Silver", "White", "Your own",
];
const CORNERS: &[&str] = &["Automatic", "Square", "Slight", "Round", "Very round"];

/// The families of letters that were found, for the list of them.
pub static FAMILIES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
fn families() -> Vec<String> {
    FAMILIES.get().cloned().unwrap_or_default()
}

/// The settings that belong to no one tool.
static GENERAL: &[Pref] = prefs! {
    "home.layout" "Layout" "Which side the list is on, and which side the suggestions with their cards and buttons. “Only the field” shows nothing until you type" Choice(&["Side by side", "Mirrored", "Stacked", "Only the field"]), "Side by side";
    "home.hint" "Words in the empty field" "What the field says before you type" Text("Apps, files, maths, anything…"), "Apps, files, maths, anything…";
    "home.heads" "Titles" "“Recent”, “Suggestions” and the others" Switch, "yes";

    "home.recent" "The list" "One thing below the other, the latest first. Until there is enough, your places fill it up" Switch, "yes";
    "home.list" "What the list holds" "What you used last, or something else" Choice(&["Recent things", "Open windows", "What you copied", "Library"]), "Recent things";
    "home.kinds" "Among the recent things" "What may be in the list" Many(kinds), "";
    "home.count" "Rows" "How many of them at most" Choice(&["4", "6", "8", "10"]), "10";
    "home.times" "Times" "“5 min ago”, at the end of a row" Switch, "yes";

    "home.suggest" "Suggestions" "What is likely wanted now, as icons" Switch, "yes";
    "home.icons" "Icons" "Smaller ones make room for more" Choice(&["Small", "Normal", "Large"]), "Normal";
    "home.names" "Names under the icons" "Without them only the chosen one says its name" Switch, "yes";
    "home.order" "Order" "“What fits now” looks at the time of the day, what you used just before and what is open already" Choice(&["What fits now", "Most used", "Used last", "Name"]), "What fits now";
    "home.first" "Always first" "Names of applications or settings, or paths, with commas between them. Ctrl+K on anything adds it too" Text("Firefox, ~/Projects"), "";
    "home.never" "Never on the first page" "Written the same way; the search still finds them" Text("Calculator, ~/Private"), "";

    "home.ideas" "Cards" "What the moment suggests, below the icons" Switch, "yes";
    "home.from" "What the cards are about" "“Things to try” fills up what is left" Many(moments), "";
    "home.power" "Buttons" "In the corner" Switch, "yes";
    "home.buttons" "Which buttons" "What cannot be undone asks first" Many(home::buttons), "Lock, Hibernate, Log out, Clipboard, Settings, Help";

    "home.resume" "Carry on where you were" "Closed without opening or copying anything, Zeph comes back with the same tool, words and row" Choice(resume::TIMES), "Off";
    "home.keywords" "Keywords" "“d monarch” or “dictionary monarch” goes straight to that tool" Switch, "yes";
    "home.commands" "Commands" "“$ htop” runs in your terminal" Switch, "yes";

    "look.style" "Style" "What the window is made of" Choice(skin::STYLES), "Glass";
    "look.theme" "Theme" "The colours of the window" Choice(&skin::THEME_NAMES), "Glass";
    "look.accent" "Accent colour" "For the main action, what is on and the caret" Choice(ACCENTS), "Desktop";
    "look.own" "Your own accent" "Such as #ff8800 or a name; used when “Your own” is chosen above" Text("#ff8800"), "";
    "look.blur" "Blur behind the window" "Automatic follows the style. Without blur the window lets less through, so that it can be read" Choice(&["Automatic", "On", "Off"]), "Automatic";
    "look.through" "See-through" "How much of the desktop shows through the window" Choice(&["Automatic", "None", "A little", "Normal", "A lot"]), "Automatic";

    "window.place" "Where it opens" "The exact middle of the screen, or along an edge or in a corner of it" Choice(skin::PLACES), "Middle";
    "window.gap" "Distance from the edge" "When it opens along an edge or in a corner" Choice(&["None", "Small", "Normal", "Large"]), "Normal";
    "window.size" "Size" "Of the whole launcher with everything in it" Choice(&["Smallest", "Small", "Normal", "Large", "Largest"]), "Normal";
    "window.corners" "Corners of the window" "Automatic follows the style" Choice(CORNERS), "Automatic";
    "window.parts" "Corners of buttons and rows" "And of cards, fields and menus" Choice(CORNERS), "Automatic";
    "window.outline" "Outline" "The line around the window" Choice(&["Automatic", "None", "Thin", "Accent"]), "Automatic";
    "window.shadow" "Shadow" "How far the window seems to float" Choice(&["Automatic", "None", "Soft", "Normal", "Deep"]), "Automatic";
    "window.mark" "Selected row" "How the row you are on stands out" Choice(&["Automatic", "Soft", "Accent", "Outline"]), "Automatic";
    "window.motion" "Movement" "Menus that grow, and lists that glide" Choice(&["Desktop", "Full", "None"]), "Desktop";

    "text.font" "Font" "Any family installed on this computer" Found(families), "Automatic";
    "text.size" "Text size" "Of the letters alone; “Size” on the page before this one makes everything larger" Choice(&["Small", "Normal", "Large", "Largest"]), "Normal";
    "text.heavy" "Heavier letters" "Easier to read on a busy desktop" Switch, "no";
    "text.signs" "Coloured signs" "The small signs of tools and settings; turned off they are all in one grey" Switch, "yes";

    "update.channel" "Versions" "Nightly ones come much more often, with the newest changes. They are less tested and can have bugs" Choice(&["Stable", "Nightly"]), "Stable";

    "models.ocr" "OCR" "Enable optical character recognition across Files, Clipboard and the OCR tool" Switch, "no";
    "models.stt" "Speech to text" "Enable local live speech recognition (Telegram TinyASR)" Switch, "no";
    "models.tts" "Text to speech" "Enable local neural Text-to-Speech voices (Piper)" Switch, "no";
    "tts.models" "TTS voice" "Downloaded Piper voice used for local reading aloud" Text("piper-en-us-lessac"), "piper-en-us-lessac";
    "browse.kind" "Category" "Filter Discover by model type" Choice(engine::models::KINDS), "All";
    "browse.source" "Registry" "Which model registry to browse and search" Choice(engine::models::SOURCES), "All registries";

    "update.models" "Update them by themselves" "Asks once a day, and has better models in place of those you use" Switch, "no";

    "memory.idle" "Idle memory limit" "Optional Linux cgroup limit. Too little memory can stop Zeph." Choice(&["8 MB", "10 MB", "16 MB", "32 MB", "Unlimited"]), "Unlimited";
    "memory.active" "Active memory limit" "Optional Linux cgroup limit while open, including workers. Low limits can interrupt recognition." Choice(&["Unlimited", "32 MB", "64 MB", "128 MB", "256 MB", "512 MB"]), "Unlimited";

    "folders.data" "What Zeph keeps" "Your history, what it learned and its lists for searching" Text("~/.config/zeph/data"), "";
    "folders.models" "Models" "Downloaded local machine learning models, with a folder for each kind" Text("~/.config/zeph/models"), "";
    "folders.ocr" "OCR models" "Downloaded models that read text from pictures, videos and documents" Text("~/.config/zeph/models/ocr"), "";
    "folders.extensions" "Extensions" "Those you made or added" Text("~/.config/zeph/extensions"), "";
};

/// Every setting: the general ones, then each tool's.
pub fn all() -> impl Iterator<Item = &'static Pref> {
    GENERAL.iter().chain(tools::ALL.iter().flat_map(|f| f.prefs()))
}

pub fn pref(key: &str) -> Option<&'static Pref> {
    all().find(|p| p.key == key)
}

/// Whether a value is a list with commas.
pub fn is_list(key: &str) -> bool {
    match pref(key).map(|p| p.kind) {
        Some(Kind::Many(_)) => true,
        Some(Kind::Text(_)) => key.ends_with(".words") || matches!(key, "home.first" | "home.never" | "files.skip" | "files.models" | "ocr.models" | "clipboard.models" | "speech.models" | "tts.models"),
        _ => false,
    }
}

/// Whether settings can begin so.
pub fn is_ours(group: &str) -> bool {
    let is = |k: &str| k.split('.').next() == Some(group);
    matches!(group, "launcher" | "keys" | "ext" | "saved") || all().any(|p| is(p.key))
}

/// What a setting is for, in one line, to stand over it in a file.
pub fn says(key: &str) -> Option<String> {
    let name = |id: &str| MODES.iter().find(|m| m.id() == id).map(|m| m.name);
    if let Some(p) = pref(key) {
        // The first thing that is said about it is enough here.
        let about = p.about.split(['.', ';', ':']).next().unwrap_or("").trim();
        let mut t = format!("{}: {about}", p.name);
        if let Kind::Choice(c) = p.kind {
            let all = c.join(", ");
            if t.chars().count() + all.chars().count() < 100 {
                t += &format!(" ({all})");
            }
        }
        return Some(t);
    }
    let (group, rest) = key.split_once('.')?;
    match (group, rest) {
        ("keys", "open") => Some("The key that opens Zeph".into()),
        ("keys", "menu") => Some("Whether Meta or Win alone opens Zeph".into()),
        ("keys", id) => Some(format!("The key that opens {}", name(id)?)),
        ("launcher", "stay") => Some("Whether Zeph waits in the background, to open at once".into()),
        ("launcher", "login") => Some("Whether Zeph starts at login".into()),
        ("update", "auto") => Some("Whether newer versions of Zeph are put in place by themselves".into()),
        (id, "on") => Some(format!("Whether there is {}", name(id)?)),
        _ => None,
    }
}

/// The key of a mode's own switch.
pub fn switch(m: &About) -> String {
    format!("{}.on", m.id())
}

/// The key that turns an extension on.
pub fn extension(id: &str) -> String {
    format!("ext.{id}.on")
}

/// What was chosen, or what is normal.
pub fn get<'a>(s: &'a Settings, key: &str) -> &'a str {
    s.get(key).unwrap_or_else(|| pref(key).map_or("", |p| p.normal))
}

pub fn on(s: &Settings, key: &str) -> bool {
    match s.get(key) {
        Some(v) => matches!(v.to_lowercase().as_str(), "yes" | "on" | "true" | "1"),
        // Extensions are off until the user wants them.
        None => !key.starts_with("ext.") && pref(key).is_none_or(|p| p.normal == "yes"),
    }
}

/// Whether it is something else than what is normal.
pub fn changed(s: &Settings, key: &str) -> bool {
    if key.ends_with(".on") || pref(key).is_some_and(|p| matches!(p.kind, Kind::Switch)) {
        return on(s, key) != on(&Settings::default(), key);
    }
    s.get(key).is_some_and(|v| pref(key).is_some_and(|p| !is_normal(p, v)))
}

/// Whether a value for any key says no more than leaving it out would.
pub fn says_nothing(key: &str, value: &str) -> bool {
    match pref(key) {
        Some(p) => is_normal(p, value),
        None if key.ends_with(".on") => value == if key.starts_with("ext.") { "no" } else { "yes" },
        None => false,
    }
}

/// Whether a value says the same as the normal one. A list does in any order.
pub fn is_normal(p: &Pref, value: &str) -> bool {
    let parts = |t: &str| {
        let mut v: Vec<String> = t.split(',').map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect();
        v.sort();
        v
    };
    p.normal == value || matches!(p.kind, Kind::Many(_)) && parts(p.normal) == parts(value)
}

/// What a setting can be.
pub fn choices(p: &Pref) -> Vec<String> {
    match p.kind {
        Kind::Choice(c) => c.iter().filter(|t| match (p.key,**t){
            ("browse.kind","TTS")=>crate::models::piper_available(),
            ("speech.source","Everything")=>!cfg!(windows),
            _=>true,
        }).map(|t| t.to_string()).collect(),
        Kind::Found(f) => std::iter::once(p.normal.to_string()).chain(f()).collect(),
        _ => Vec::new(),
    }
}

/// Parse a memory limit setting like `"10 MB"` into bytes, or `None` for `"Unlimited"`.
pub fn memory_bytes(s: &Settings, key: &str) -> Option<u64> {
    let val = get(s, key).trim();
    if val.eq_ignore_ascii_case("unlimited") || val.is_empty() {
        return None;
    }
    let mb: u64 = val.split_whitespace().next()?.parse().ok()?;
    (mb > 0).then_some(mb)?.checked_mul(1024 * 1024)
}

/// The parts of a list, without those that say nothing.
pub fn list<'a>(s: &'a Settings, key: &str) -> Vec<&'a str> {
    get(s, key).split(',').map(str::trim).filter(|w| !w.is_empty()).collect()
}

/// Whether `name` was turned off in a list of what is off.
pub fn off(s: &Settings, key: &str, name: &str) -> bool {
    get(s, key).split(',').any(|w| w.trim() == name)
}

/// The tools that are turned on, in the order of the menu.
pub fn modes(s: &Settings) -> Vec<&'static About> {
    let there = |m: &About| {
        (m.mode != Mode::System || desk::system().has_panels())
            && (m.mode != Mode::Ocr || on(s, crate::models::OCR_ENABLED))
            && (m.mode != Mode::Stt || on(s, crate::models::STT_ENABLED))
    };
    MODES.iter().filter(|m| on(s, &switch(m)) && there(m)).collect()
}

pub fn accent(name: &str) -> Option<Color> {
    Some(Color::rgb(match name {
        "Blue" => 0x3f82f7,
        "Purple" => 0x8b5cf6,
        "Pink" => 0xe84a9c,
        "Red" => 0xe5484d,
        "Orange" => 0xe8772e,
        "Green" => 0x2f9e5b,
        "Teal" => 0x12989a,
        "Silver" => 0x767f8d,
        "Sky" => 0x1f9bd8,
        "Lime" => 0x6f9c1f,
        "Yellow" => 0xbf8f0c,
        "Rose" => 0xe0527a,
        "Magenta" => 0xc743c9,
        "Indigo" => 0x5a63e8,
        "Brown" => 0x97694a,
        "White" => 0xb9c0cb,
        _ => return None,
    }))
}

/// The pages, in their order.
pub fn pages() -> Vec<Page> {
    // The models are chosen in a list of their own on each tool's page.
    let of = |start: &str| all().filter(|p| p.key.starts_with(start) && !matches!(p.key, crate::models::CHOSEN | crate::models::OCR_MODELS | crate::models::CLIPBOARD_MODELS | crate::models::STT_MODELS | crate::models::TTS_MODELS)).collect::<Vec<_>>();
    let mut v = vec![
        Page { name: "First page", glyph: Glyph::Search, color: Color::rgb(0x9aa4b2), about: "What Zeph shows before you type", mode: None, prefs: of("home.") },
        Page { name: "Style and colours", glyph: Glyph::Palette, color: Color::rgb(0xff6bd6), about: "What the window is made of, and its colours", mode: None, prefs: of("look.") },
        Page { name: "Window", glyph: Glyph::Window, color: Color::rgb(0x5ac8fa), about: "Where it opens, how large and how round it is", mode: None, prefs: of("window.") },
        Page { name: "Text", glyph: Glyph::Text, color: Color::rgb(0xffb454), about: "The letters and signs", mode: None, prefs: of("text.") },
    ];
    v.extend(MODES.iter().map(|m| Page { name: m.name, glyph: m.glyph, color: m.color, about: m.what, mode: Some(m.mode), prefs: of(&format!("{}.", m.id())) }));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_setting_has_a_page() {
        let shown: usize = pages().iter().map(|p| p.prefs.len()).sum();
        // What is about updates has its rows there, memory limits are on
        // Resources, model switches/marketplace controls are on Models/Marketplace,
        // the folders are with the data, and per-tool model lists are shown as
        // dedicated model groups.
        assert_eq!(shown + 14 + engine::folders::ALL.len(), all().count());
        assert!(engine::folders::ALL.iter().all(|k| pref(k).is_some()));
        assert!([
            crate::update::CHANNEL,
            crate::models::AUTO,
            crate::models::OCR_ENABLED,
            crate::models::STT_ENABLED,
            crate::models::TTS_ENABLED,
            "browse.kind",
            "browse.source",
            crate::models::CHOSEN,
            crate::models::OCR_MODELS,
            crate::models::CLIPBOARD_MODELS,
            crate::models::STT_MODELS,
            crate::models::TTS_MODELS,
            crate::models::ON,
            "memory.idle",
            "memory.active",
        ].iter().all(|k| pref(k).is_some()));
        for p in all() {
            if let Choice(c) = p.kind {
                assert!(c.contains(&p.normal), "{}", p.key);
            }
        }
    }

    #[test]
    fn keywords_name_one_tool() {
        let mut seen = std::collections::HashMap::new();
        for m in MODES {
            let words = list(&Settings::default(), &format!("{}.words", m.id())).into_iter().map(String::from).collect::<Vec<_>>();
            assert!(words.contains(&m.key.to_string()), "{} has its letter", m.name);
            for w in words {
                assert!(seen.insert(w.clone(), m.name).is_none(), "{w}");
            }
        }
    }

    #[test]
    fn a_list_is_normal_in_any_order() {
        let set = |v: &str| Settings::read(&format!("home.buttons = {v}\n"));
        assert!(!changed(&set("Hibernate, Log out, Clipboard, Settings, Help, Lock"), "home.buttons"));
        assert!(changed(&set("Hibernate, Log out, Clipboard, Settings, Help"), "home.buttons"));
        assert!(changed(&set(""), "home.buttons"), "all of them on");
    }

    #[test]
    fn says_it_in_a_line() {
        for k in all().map(|p| p.key.to_string()).chain(["keys.files", "keys.open", "web.on", "update.auto"].map(String::from)) {
            let t = says(&k).unwrap_or_default();
            assert!((8..130).contains(&t.chars().count()) && !t.contains('\n'), "{k}: {t}");
        }
    }

    #[test]
    fn turns_off() {
        let s = Settings::read("web.on = no\ntranslate.off = Persian, German\n");
        assert!(!modes(&s).iter().any(|m| m.mode == Mode::Web));
        assert!(modes(&s).iter().any(|m| m.mode == Mode::Files));
        assert!(off(&s, "translate.off", "German") && !off(&s, "translate.off", "French"));
    }
}
