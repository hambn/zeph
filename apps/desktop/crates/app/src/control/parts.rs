//! What pages are made of, and what can be done with it.

use super::find::Found;
use crate::item::Icon;
use crate::prefs::Pref;
use crate::ui::glyphs::Glyph;
use host::Mods;
use host::keys::{Action, Code};
use paint::canvas::Color;
use paint::picture::Picture;
use std::borrow::Cow;
use std::path::PathBuf;
use std::rc::Rc;

/// What the left side leads to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Nav {
    /// One of `pages`.
    Prefs(usize),
    /// Machine learning models: OCR, Speech to text, Text to speech.
    Models,
    SttModels,
    TtsModels,
    /// App-store Marketplace for discovering & installing Zeph-compatible models.
    Browse,
    Extensions,
    /// Where it lives, its keys and the other launchers.
    Setup,
    Shortcuts,
    /// What it and the others take of the computer.
    Load,
    Data,
    Update,
    /// Everything that was changed, and the way back.
    Changed,
    /// What it is, and what goes over the network.
    About,
}

/// What a button does.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// Only after a yes: the question, the word for yes, and what then.
    Ask(String, &'static str, Box<Do>),
    Open(String),
    /// Have this folder where was typed, or in its usual place.
    Place(&'static str, bool),
    Create,
    Fetch,
    Drop(String),
    /// Something for the library, or something out of it.
    Shelve,
    Unshelve(String),
    Login,
    Install,
    /// Open the launcher.
    Show,
    /// End the launcher that waits.
    Quit,
    /// Whether the launcher waits while its window is closed.
    Stay,
    RemoveAll,
    Go(Nav),
    Copy(String),
    /// Listen for the key of this action.
    Record(String),
    ClearKey(String),
    /// This key for this action, whoever has it now.
    UseKey(String, Code),
    Default,
    Claim(Action, Vec<Code>),
    GiveBack(Action),
    /// Another launcher.
    Stop(String),
    Allow(String),
    Shortcuts,
    Start,
    ForgetCopies,
    ForgetHabits,
    EmptyCache,
    Remove,
    /// Ask for the version that was published last, and put it in place.
    Check,
    Update,
    /// Whether the launcher does that by itself.
    Auto,
    /// The same from the source.
    CheckSource,
    Build,
    /// All of a list on or off.
    All(&'static str, bool),
    /// Fetch the recommended models, or this one (`kind`, `id`), and use them.
    GetBest(&'static str),
    GetModel(&'static str, String),
    /// Download a verified Zeph-compatible model from the Marketplace (`kind`, `id`).
    GetRemote(String, String),
    /// Open or close a model's Marketplace detail sheet.
    BrowseOpen(String, String),
    BrowseBack,
    /// Open Marketplace filtered to a specific category (`"All"`, `"OCR"`, `"STT"`, `"TTS"`).
    BrowseCategory(&'static str),
    /// Run a live online search in Marketplace, or reset filters.
    BrowseSearch,
    BrowseClear,
    /// End that.
    Halt,
    /// Toggle a downloaded model for a specific tool's setting key.
    UseToolModel(&'static str, &'static str, String, bool),
    DropModel(String, String),
    /// The same as with versions, for those that are used.
    CheckModels,
    UpdateModels,
    /// Back to what is normal, for these.
    Reset(Vec<String>),
    ResetAll,
}

pub struct Button {
    pub name: Cow<'static, str>,
    /// Drawn in place of the name.
    pub glyph: Option<Glyph>,
    pub act: Do,
    pub red: bool,
}

pub enum Control {
    None,
    Switch(String),
    /// A switch for something that is not in the settings.
    Turn(Do, bool),
    Pick(&'static Pref),
    /// Text kept under this name, and what to say while it is empty.
    Text(String, &'static str),
    Keys(String),
    /// Only to be read.
    Value(String),
    /// The key of an action, which can be another one.
    Key(String, Option<Code>),
    /// What the two columns of keys are, and whether the second one is there.
    Heads(bool),
    /// The key of a tool while Zeph is open, and the one from anywhere.
    Both(String, Anywhere),
}

/// What stands in the column of keys that work anywhere.
pub enum Anywhere {
    /// The column is not there.
    Not,
    /// The key of this action, which can be another one.
    Key(String, Option<Code>),
    /// The line for the file of a desktop that keeps its own.
    Line(String),
}

/// While the keys for an action are chosen.
pub struct Record {
    pub id: String,
    /// All that were held together.
    pub held: Mods,
}

/// What stands below a row, over its whole width.
pub enum Below {
    None,
    /// Small pictures of the first page.
    Layouts,
    Styles,
    Themes,
    Accents,
    Places,
    Many(&'static str, Vec<String>),
    Lines(Vec<String>),
    /// A share of the longest one.
    Bar(f32, Color),
    /// The last while, newest last, and the least the top stands for.
    Chart(Vec<f32>, f32, Color),
    /// Parts of a whole, with what to say about each.
    Parts(Vec<(String, u64, Color)>),
    /// Names and their keys, in two columns.
    Grid(Vec<(&'static str, &'static str)>),
}

pub struct Row {
    pub title: String,
    /// A word that stands out beside the title.
    pub tag: &'static str,
    pub note: String,
    pub warn: String,
    pub icon: Option<Icon>,
    pub picture: Option<Rc<Picture>>,
    pub control: Control,
    pub buttons: Vec<Button>,
    pub below: Below,
    /// What puts it back, when it is not as it came.
    pub reset: Option<Do>,
}

impl Row {
    pub fn new(title: impl Into<String>, note: impl Into<String>, control: Control) -> Row {
        Row { title: title.into(), tag: "", note: note.into(), warn: String::new(), icon: None, picture: None, control, buttons: Vec::new(), below: Below::None, reset: None }
    }

    pub fn reset(mut self, changed: bool, back: Do) -> Row {
        self.reset = changed.then_some(back);
        self
    }

    pub fn button(mut self, name: impl Into<Cow<'static, str>>, act: Do) -> Row {
        self.buttons.push(Button { name: name.into(), glyph: None, act, red: false });
        self
    }

    pub fn small(mut self, glyph: Glyph, act: Do) -> Row {
        self.buttons.push(Button { name: "".into(), glyph: Some(glyph), act, red: false });
        self
    }

    pub fn red(mut self) -> Row {
        if let Some(b) = self.buttons.last_mut() {
            b.red = true;
        }
        self
    }

    pub fn value(mut self, t: impl Into<String>) -> Row {
        self.control = Control::Value(t.into());
        self
    }

    pub fn below(mut self, b: Below) -> Row {
        self.below = b;
        self
    }

    pub fn line(glyph: Glyph, title: impl Into<String>, note: impl Into<String>) -> Row {
        let mut r = Row::new(title, note, Control::None);
        r.icon = Some(Icon::Line(glyph, Color(0xc8f0f2f6)));
        r
    }
}

#[derive(Default)]
pub struct Group {
    pub title: String,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Solid,
    /// Where the window is taken to move it.
    Grip,
    /// An edge or a corner that can be pulled: 1 top, 2 bottom, 4 left, 8 right.
    Edge(u32),
    Minimize,
    Maximize,
    Close,
    Find,
    Page(Nav),
    /// One of what the search lists.
    Found(Found),
    /// Empties the search field.
    Clear,
    Switch(String),
    Pick(&'static str),
    /// A value for a setting.
    Set(&'static str, String),
    /// One of a list, on or off.
    Part(&'static str, String),
    Text(String),
    Option(usize),
    Do(Do),
    /// How the tool works, or its settings.
    Guide(bool),
    /// One of what can be pressed in what is read.
    Read(usize),
    No,
    Yes,
    /// Beside an open list; pressing there closes it.
    Away,
    /// Something to do with the selected text, in its menu.
    Clip(Cmd),
    /// A scrollbar.
    Bar(Scrolls),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Cut,
    Copy,
    Paste,
    All,
}

pub const CMDS: [(Cmd, &str, &str); 4] = [(Cmd::Cut, "Cut", "Ctrl+X"), (Cmd::Copy, "Copy", "Ctrl+C"), (Cmd::Paste, "Paste", "Ctrl+V"), (Cmd::All, "Select all", "Ctrl+A")];

/// The parts that scroll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scrolls {
    Side,
    Page,
    Read,
}

/// What follows the pointer while its button is held.
#[derive(Clone, Copy, PartialEq)]
pub enum Drag {
    /// Selecting text.
    Select,
    /// A scrollbar, taken this far below its top.
    Bar(Scrolls, f32),
}

#[derive(Clone)]
pub enum Menu {
    Pick(&'static Pref, usize),
    Ask(String, &'static str, Do),
    /// The menu of a text field, and what is marked in it.
    Edit(usize),
}

#[derive(Clone, Default)]
pub struct Facts {
    pub installed: bool,
    /// The system's package that holds it, if one does.
    pub package: Option<crate::update::Package>,
    /// The version that is installed, when this is another build.
    pub other: Option<String>,
    pub login: bool,
    pub stay: bool,
    /// Bytes of memory of the launcher that waits.
    pub memory: Option<u64>,
    pub cache: u64,
    /// Of the program, of settings and history, and of the models.
    pub program: u64,
    pub kept: u64,
    pub models: u64,
    pub copies: usize,
    pub habits: bool,
    pub source: Option<PathBuf>,
}

/// What the window itself is asked to do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wish {
    Carry,
    Minimize,
    Maximize(bool),
    /// Pull an edge or a corner.
    Stretch(u32),
    /// The desktop's menu for the window, at a place in it.
    Menu(i32, i32),
}
