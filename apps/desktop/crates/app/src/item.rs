//! What a list shows, and what can be done with it.

use crate::launcher::filters::Filter;
use crate::ui::doc::Block;
use crate::ui::glyphs::Glyph;
use engine::files::Item;
use engine::maths::Answer;
use paint::canvas::Color;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mode {
    Home,
    Apps,
    Files,
    Clipboard,
    Windows,
    Emoji,
    Translate,
    Dictionary,
    Maths,
    /// Not a page of its own: maths, turned to its graph.
    Graph,
    Colors,
    Convert,
    Web,
    Playing,
    Library,
    System,
    Session,
    Help,
}

pub struct About {
    pub mode: Mode,
    pub name: &'static str,
    /// Other words that find it.
    pub words: &'static str,
    pub glyph: Glyph,
    pub color: Color,
    /// With Ctrl.
    pub key: char,
    pub hint: &'static str,
    pub what: &'static str,
}

impl About {
    /// The word for it on the command line.
    pub fn id(&self) -> String {
        self.name.split(' ').next().unwrap_or("").to_lowercase()
    }
}

/// The mode a command names, by its id or another word for it.
pub fn named(s: &str) -> Option<Mode> {
    let s = s.to_lowercase();
    MODES.iter().find(|m| m.id() == s).or_else(|| MODES.iter().find(|m| m.words.split(' ').any(|w| w == s))).map(|m| m.mode)
}

/// Every feature, in the order of the menu.
pub use crate::features::MODES;

impl Mode {
    pub fn about(self) -> Option<&'static About> {
        MODES.iter().find(|m| m.mode == self)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Icon {
    /// Names in the icon theme, or paths, best first.
    Theme(Vec<String>),
    /// A file: its picture if it has one, else the icon of its type.
    File(String, Vec<String>),
    Line(Glyph, Color),
    Emoji(String),
    Swatch(Color),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Session {
    Lock,
    Sleep,
    Hibernate,
    LogOut,
    Restart,
    ShutDown,
    Firmware,
    SwitchUser,
}

#[derive(Clone, Debug)]
pub enum What {
    App(usize),
    /// A page of the desktop's settings.
    Panel(usize),
    /// One of an application's own actions.
    AppAction(usize, usize),
    File(Item),
    Mode(Mode),
    Web { engine: usize, q: String },
    Address(String),
    Answer(Answer),
    /// One moment in two places.
    Clock(engine::convert::Clocks),
    /// Functions to draw, as written.
    Graph(String),
    Clip(u64),
    Window(host::Window),
    Session(Session),
    Player(usize),
    /// 0xrrggbb
    Color(u32),
    Emoji(u16),
    /// A text to put in another language: from, to, text.
    Translate(Option<&'static str>, &'static str, String),
    /// A word that was looked up.
    Word(String),
    /// One of the user's own links or texts, and the words to go in it.
    Kept(String, String),
    /// A result of a web search.
    Found(engine::pages::Found),
    /// Something to fetch when chosen.
    Ask(Mode, String),
    /// Something to type, as an example.
    Try(Mode, String),
    /// Programs of one name.
    Process(String, Vec<i32>, u64),
    Brightness(u32),
    /// Something with actions of its own.
    Idea(Vec<Action>),
    /// A line of the help: its keys, and more about it.
    Help(String, String),
    Pick,
}

#[derive(Clone, Debug)]
pub struct Row {
    /// What it is counted under when used.
    pub id: String,
    pub icon: Icon,
    pub title: String,
    pub note: String,
    pub side: String,
    pub what: What,
}

#[derive(Clone, Debug)]
pub enum Act {
    /// An application, and which of its actions if not itself.
    Launch(usize, Option<usize>),
    Open(Vec<String>),
    OpenWith(usize, Vec<String>),
    Reveal(String),
    Terminal(String),
    Url(String),
    Copy(host::Clip),
    /// Copy a text and stay.
    CopyStay(String),
    /// Enter a mode with this typed.
    Type(Mode, String),
    Enter(Mode),
    Browse(String),
    Window(String, host::WindowAction),
    Confirm { ask: String, yes: &'static str, act: Box<Act> },
    Session(Session),
    /// Turn a filter on, or off again.
    Filter(Filter),
    NoFilters,
    /// Let one of these be chosen.
    Menu(Vec<Action>),
    Trash(Vec<String>),
    Forget(String),
    /// Add a name to a list in the settings, or take it out.
    Listed(&'static str, String, bool),
    CopyClip(u64),
    ClipDrop(u64),
    ClipPin(u64),
    ClipClear,
    Media(String, &'static str),
    /// How loud a stream of the sound server is, and what to do about it.
    Sound(u32, f64, &'static str),
    Kill(Vec<i32>, bool),
    Fetch(Mode, String),
    Translate(Option<&'static str>, &'static str, String),
    Say(String),
    /// Tell an extension to do this.
    Extend(String, String),
    /// Run a line in a terminal, or without a window.
    Shell(String, bool),
    EmptyTrash,
    /// Open one of the desktop's settings.
    Panel(usize),
    /// Keep a text under a word, or drop what is there.
    Shelve(String, Option<String>),
    /// Ask for a word to keep this text under.
    Name(String),
    /// Open the settings at a page, or where they begin.
    Settings(String),
    /// Open the help at a feature.
    Learn(Mode),
    /// Play a recording from the internet.
    /// A recording of a word, and the word, for when it is not to be had.
    Play(String, String),
    /// Minutes to move the clocks by; 0 is back to where they were.
    Shift(i64),
    /// Let the language be chosen that a text is in, or is to be in.
    PickFrom,
    PickTo,
    From(Option<&'static str>),
    To(&'static str),
    SwapWords,
    /// Read a text of this language aloud.
    Speak(&'static str, String),
    Brightness(u32),
    /// Choose a colour from the screen.
    Pick,
    Compare(u32),
    /// Look at the compared colour, and compare it with this one.
    Swap(u32),
    Tone(usize),
    /// Keep a sum among the earlier ones and copy its result, or go on with it.
    Keep(String, String, bool),
    ForgetColor(u32),
    ForgetSum(String),
    /// In, out, or with 0 back to where it started.
    Zoom(i32),
    CopyGraph(String),
}

#[derive(Clone, Debug)]
pub struct Action {
    pub glyph: Glyph,
    pub name: String,
    pub key: &'static str,
    pub act: Act,
    /// An application's icon in place of the line drawing.
    pub icon: Option<Icon>,
}

pub fn action(glyph: Glyph, name: impl Into<String>, key: &'static str, act: Act) -> Action {
    Action { glyph, name: name.into(), key, act, icon: None }
}

/// The top of the details panel.
#[derive(Clone, Debug)]
pub enum Art {
    Icon(Icon),
    /// A picture file, shown as large as fits.
    Photo(String),
    /// A window's picture, by its id, and what to show until it comes.
    Window(String, Icon),
    /// A result, in large type.
    Big(String),
    /// The beginning of a text; `true` for code.
    Text(String, bool),
    /// Something to read and scroll, in place of the title and all below it.
    Doc(std::rc::Rc<Vec<Block>>),
    Graph(String),
    Color(u32),
    Emoji(u16),
    Player(usize),
    Files,
}

#[derive(Clone, Debug)]
pub struct Details {
    pub art: Art,
    pub title: String,
    pub about: String,
    pub facts: Vec<(String, String)>,
    pub tags: Vec<(Glyph, String, Option<Act>)>,
    pub acts: Vec<Action>,
}
