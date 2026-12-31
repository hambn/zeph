//! Live Speech-to-Text (STT) tool powered by Telegram's TinyASR INT4 models.
//!
//! Features selective audio capture (Microphone, System sound, individual
//! running applications, or Everything combined), live streaming transcription
//! with animated level meter, optional Direct Input dictation into any focused
//! input field, and a rich interactive transcript review UI with word/segment
//! selection and quick actions (Copy, Insert, Translate, Define, Web, Library, Speak).

pub mod acts;
pub mod canvas;
pub mod help;
pub mod state;

pub use state::State;

use super::Tool;
use crate::control::{ControlApp, Group};
use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Mode};
use crate::launcher::{App, Hit, rows::List};
use crate::prefs::{Kind::*, Pref, prefs};
use crate::ui::glyphs::Glyph;
use host::{Host, Key, Mods};
use paint::canvas::{Canvas, Color};

pub struct Stt;

pub const ABOUT: About = About {
    mode: Mode::Stt,
    name: "Speech to text",
    words: "stt voice speech dictate mic transcribe audio",
    glyph: Glyph::Mic,
    color: Color::rgb(0x38bdf8),
    key: 'i',
    hint: "Press Space to start listening, or pick a source below…",
    what: "Live local speech recognition from microphone, system audio, or any app",
};

static PREFS: &[Pref] = prefs! {
    "speech.words" "Keywords" "Words that open Speech to text from the first page" Text("i, stt, voice, speech, dictate, mic"), "i, stt, voice, speech, dictate, mic";
    "speech.source" "Default audio source" "Which audio source is selected when Speech to text opens" Choice(&["Microphone", "System sound", "Everything"]), "Microphone";
    "speech.direct" "Direct input by default" "Hide the launcher while listening and type recognized speech directly into the focused input field" Switch, "no";
    "speech.auto_copy" "Copy transcript on stop" "Automatically copy the recognized transcript to your clipboard when recording stops" Switch, "no";
    "speech.models" "Speech-to-text models" "Which downloaded Telegram TinyASR model to use" Text("tinyasr-en-es-it-pt"), "tinyasr-en-es-it-pt";
};

impl Tool for Stt {
    fn about(&self) -> &'static About {
        &ABOUT
    }

    fn prefs(&self) -> &'static [Pref] {
        PREFS
    }

    fn page(&self) -> &'static Page {
        &help::PAGE
    }

    fn scenes(&self) -> &'static [Scene] {
        help::SCENES
    }

    fn resumes(&self) -> bool {
        true
    }

    fn rows(&self, _: &App, _: &str) -> List {
        List::default()
    }

    fn draw(&self, a: &mut App, c: &mut Canvas) -> bool {
        canvas::draw(a, c)
    }

    fn key(&self, a: &mut App, key: Key, letter: char, mods: Mods, host: &mut dyn Host) -> bool {
        canvas::key(a, key, letter, mods, host)
    }

    fn wheel(&self, a: &mut App, _: (f32, f32), dy: f32, _: bool) -> bool {
        canvas::wheel(a, dy)
    }

    fn dragged(&self, a: &mut App, hit: &Hit, from: (f32, f32), to: (f32, f32)) {
        if *hit == Hit::SttStage {
            canvas::dragged(a, from, to);
        }
    }

    fn enter(&self, a: &mut App) {
        acts::prepare(a);
    }

    fn settle(&self, a: &mut App) {
        if !crate::models::stt_enabled(&a.world.set) {
            acts::stop_silent(a);
            crate::models::hub().unload(ml::Kind::Stt);
        }
    }

    fn forget(&self, a: &mut App) {
        if !a.tools.stt.direct_active() {
            acts::stop_silent(a);
        }
    }

    fn settings(&self, a: &ControlApp) -> Vec<Group> {
        if !a.on(crate::models::STT_ENABLED) {
            return vec![Group {
                title: "Models".into(),
                rows: vec![
                    crate::control::Row::new(
                        "Speech to text is disabled",
                        "Turn Speech to text on in Models → Speech to text to download Telegram TinyASR models and use this tool",
                        crate::control::Control::None,
                    )
                    .button("Open Models", crate::control::Do::Go(crate::control::Nav::SttModels)),
                ],
            }];
        }
        vec![Group {
            title: "Telegram TinyASR models".into(),
            rows: a.stt_model_rows(),
        }]
    }

    fn bytes(&self, a: &App) -> usize {
        a.tools.stt.segments.iter().map(|s| s.text.len()).sum::<usize>() + a.tools.stt.partial.len()
    }
}
