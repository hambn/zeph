//! What Zeph asks of the system it runs on, besides a window: players,
//! sound, power, settings pages and so on.
//!
//! Every question has an answer for a system that cannot do it, so a new one
//! can begin with none of them and add them one at a time.

use crate::keys::Shortcuts;
use std::path::Path;
use std::time::SystemTime;

pub type Outcome<T = ()> = Result<T, String>;

fn not_yet<T>() -> Outcome<T> {
    Err("this is not possible on this system yet".into())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    /// Its name on the bus.
    pub id: String,
    pub name: String,
    /// Its desktop file, without the ending.
    pub entry: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The cover: a file here, or an https address.
    pub art: String,
    pub playing: bool,
    /// In seconds; nought when unknown.
    pub length: f64,
    pub at: f64,
    pub volume: Option<f64>,
    pub genre: String,
    /// Where it is from: an address or a file.
    pub url: String,
    /// Whether it can go to the next, to the one before, and to any moment.
    pub can: (bool, bool, bool),
    /// Which stream of the sound server is its own, and what is known from there.
    pub stream: Option<u32>,
    pub muted: bool,
    pub mic: bool,
    pub role: String,
    /// It only makes sound, and cannot be told to play or pause.
    pub stream_only: bool,
}

/// One program that sends sound out, or takes it in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stream {
    pub index: u32,
    pub name: String,
    pub binary: String,
    pub title: String,
    pub role: String,
    pub volume: f64,
    pub muted: bool,
    pub idle: bool,
}

/// What one process takes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Figures {
    /// What it keeps, with the pictures of its windows, without the program
    /// files that others use as well.
    pub memory: u64,
    /// Seconds of processor time, and since it began.
    pub cpu: f64,
    pub age: f64,
    pub threads: u32,
}

/// One entry for each name: the processes and the memory they use together.
pub type Processes = Vec<(String, Vec<i32>, u64)>;

/// One entry of the system's own list of emoji, which is in Unicode's order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub text: String,
    pub name: String,
    pub words: String,
    /// Its place among the groups that `engine::emoji` lists.
    pub group: u8,
}

/// A site someone else set up to be searched by a short word.
#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub name: String,
    pub keys: Vec<String>,
    /// With `%s` where the words go.
    pub url: String,
}

/// One page of the desktop's own settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel {
    pub id: String,
    pub name: String,
    pub about: String,
    pub icon: String,
    /// Where System Settings shows it.
    pub group: String,
    /// What opens it.
    pub line: Vec<String>,
    /// Folded, to compare with.
    pub title: String,
    pub other: Vec<String>,
    pub text: String,
    /// Where it comes in the order of the settings.
    pub place: (u32, String),
}

/// A captured screen image: either encoded image bytes (PNG/JPEG) or
/// premultiplied ARGB pixels `(width, height, pixels)`.
#[derive(Clone, Debug)]
pub enum Capture {
    Encoded(Vec<u8>),
    Pixels(usize, usize, Vec<u32>),
}

/// Kind of selectable audio capture source for live Speech-to-Text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AudioSourceKind {
    Mic,
    System,
    App,
    All,
}

/// One selectable audio capture source (microphone, system output, specific app, or everything).
#[derive(Clone, Debug, PartialEq)]
pub struct AudioSource {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub kind: AudioSourceKind,
    /// Sound server stream index when capturing a specific app.
    pub stream_index: Option<u32>,
    /// Sound server device name (for a specific mic or output monitor).
    pub device: Option<String>,
}

/// Calls here may wait for an answer, so none belongs on the thread that draws.
pub trait System: Sync {
    // ---- playing and sound ----

    /// Everything that plays, what plays now first.
    fn players(&self) -> Vec<Player> {
        Vec::new()
    }

    /// `PlayPause`, `Next`, `Previous`, `Louder`, `Quieter`, `Back`,
    /// `Forward` or `Raise`.
    fn media(&self, _player: &str, _what: &str) -> Outcome {
        not_yet()
    }

    /// The programs that send sound out, and those that take it in.
    fn streams(&self) -> (Vec<Stream>, Vec<Stream>) {
        Default::default()
    }

    /// Change how loud one program is, from `now`: `Louder`, `Quieter` or `Mute`.
    fn sound(&self, _stream: u32, _now: f64, _what: &str) -> Outcome {
        not_yet()
    }

    /// Play a sound file.
    fn play(&self, _file: &Path) -> Outcome {
        not_yet()
    }

    /// Whether text can be read aloud.
    fn speaks(&self) -> bool {
        false
    }

    fn speak(&self, _language: &str, _text: &str) -> Outcome {
        not_yet()
    }

    // ---- the machine and the session ----

    /// Which of `Suspend`, `Hibernate`, `Firmware` this machine can do.
    fn able(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// `Lock`, `Suspend`, `Hibernate`, `LogOut`, `Restart`, `ShutDown`,
    /// `Firmware` or `SwitchUser`.
    fn power(&self, _what: &str) -> Outcome {
        not_yet()
    }

    /// Every screen that can, to this many hundredths.
    fn brightness(&self, _percent: u32) -> Outcome {
        not_yet()
    }

    // ---- programs, windows and files ----

    fn processes(&self) -> Processes {
        Vec::new()
    }

    fn figures(&self, _pid: i32) -> Option<Figures> {
        None
    }

    /// Keep a program we started apart from us, so that it does not end with us.
    fn own_scope(&self, _pid: u32, _name: &str) {}
    /// Enforce or lift a hard OS memory limit (`None` = unlimited) on this process's own scope.
    fn limit_memory(&self, _bytes: Option<u64>) {}
    /// A window's picture: width, height, premultiplied pixels.
    fn preview(&self, _window: &str) -> Option<(usize, usize, Vec<u32>)> {
        None
    }

    /// Show files in the file manager, selected.
    fn reveal(&self, _paths: &[String], _token: &str) -> bool {
        false
    }

    /// Let a colour be picked anywhere on the screen. `None` when called off.
    fn pick_color(&self) -> Outcome<Option<u32>> {
        not_yet()
    }

    /// Capture the current screen state for cropping and OCR. `None` when cancelled.
    fn capture_screen(&self) -> Outcome<Option<Capture>> {
        not_yet()
    }

    /// Selectable audio capture sources for Speech-to-Text (microphone, system audio,
    /// individual running apps, and combined mic + system).
    fn audio_sources(&self) -> Vec<AudioSource> {
        Vec::new()
    }

    /// Type text directly into the currently focused application input field.
    fn type_text(&self, _text: &str) -> Outcome {
        not_yet()
    }

    // ---- what is installed ----

    /// Its list of emoji, where it keeps one, in Unicode's order.
    fn emoji(&self) -> Vec<Known> {
        Vec::new()
    }

    /// Sites the desktop can search by a short word, such as "imdb:matrix".
    fn sites(&self) -> Vec<Site> {
        Vec::new()
    }

    // ---- the desktop's own ----

    /// Its accent colour, as 0xrrggbb, if it has one.
    fn accent(&self) -> Option<u32> {
        None
    }

    /// The colours of its windows: one beside the main one, and the main one.
    fn window_colors(&self) -> Option<(u32, u32)> {
        None
    }

    /// False for people who turned movement off.
    fn animations(&self) -> bool {
        true
    }

    /// The program with the page where it lets keys be chosen.
    fn shortcut_page(&self) -> Option<&'static [&'static str]> {
        None
    }

    /// Keys that work anywhere, where the desktop lets a program set them.
    fn shortcuts(&self) -> Option<Box<dyn Shortcuts>> {
        None
    }

    /// Whether the desktop's settings have pages that can be opened one by one.
    fn has_panels(&self) -> bool {
        false
    }

    /// Tells when those pages changed.
    fn panels_stamp(&self) -> Option<SystemTime> {
        None
    }

    fn panels(&self) -> Vec<Panel> {
        Vec::new()
    }
}
