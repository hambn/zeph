//! Local machine learning models: OCR, Speech-to-Text (Telegram TinyASR), and
//! Text-to-Speech (Piper voices), plus automatic recommended-model updates.

use crate::launcher::App;
use crate::{desk, prefs};
use engine::models::{self, Change, Model, OCR};
use engine::settings::Settings;
use engine::{dirs, time};
use std::path::PathBuf;

/// Global master switches in `Models → OCR / STT / TTS` (all off by default).
pub const OCR_ENABLED: &str = "models.ocr";
pub const STT_ENABLED: &str = "models.stt";
pub const TTS_ENABLED: &str = "models.tts";
/// Whether OCR indexing in Files is enabled.
pub const ON: &str = "files.pictures";
/// The OCR models used by Files, of those that are downloaded.
pub const CHOSEN: &str = "files.models";
/// The OCR models used by the standalone OCR tool.
pub const OCR_MODELS: &str = "ocr.models";
/// The OCR models used by Clipboard.
pub const CLIPBOARD_MODELS: &str = "clipboard.models";
/// The downloaded STT model(s) used by the Speech-to-Text tool.
pub const STT_MODELS: &str = "speech.models";
/// The downloaded TTS voice(s) used for local reading aloud.
pub const TTS_MODELS: &str = "tts.models";
/// Whether better ones are fetched without being asked for.
pub const AUTO: &str = "update.models";

const DAY: u64 = 86400;

pub fn chosen(s: &Settings) -> Vec<String> {
    chosen_for(s, CHOSEN)
}

pub fn chosen_for(s: &Settings, key: &str) -> Vec<String> {
    prefs::list(s, key).into_iter().map(String::from).collect()
}

/// Whether OCR is globally enabled in `Models → OCR`.
pub fn ocr_enabled(s: &Settings) -> bool {
    prefs::on(s, OCR_ENABLED)
}

/// Whether Speech-to-Text is globally enabled in `Models → Speech to text`.
pub fn stt_enabled(s: &Settings) -> bool {
    prefs::on(s, STT_ENABLED)
}

/// Resolve downloaded OCR model folders for a specific tool setting key,
/// falling back to `files.models` and then any downloaded OCR model if empty.
pub fn folders_for(s: &Settings, key: &str) -> Vec<PathBuf> {
    if !ocr_enabled(s) {
        return Vec::new();
    }
    let ids = chosen_for(s, key);
    let mut folders = models::chosen(OCR, &ids.iter().map(String::as_str).collect::<Vec<_>>());
    if folders.is_empty() && key != CHOSEN {
        let fallback = chosen(s);
        folders = models::chosen(OCR, &fallback.iter().map(String::as_str).collect::<Vec<_>>());
    }
    if folders.is_empty() {
        let ready: Vec<String> = models::downloaded(OCR).into_iter().map(|m| m.id).collect();
        folders = models::chosen(OCR, &ready.iter().map(String::as_str).collect::<Vec<_>>());
    }
    folders
}

/// Shared process-wide ML hub so Files, OCR tool, Clipboard, and STT reuse loaded models.
pub fn hub() -> &'static ml::Hub {
    static HUB: ml::Hub = ml::Hub::new();
    &HUB
}

/// Use a model or not. One that does all by itself takes the place of another
/// that does; those for other letters are used along with it.
pub fn choose(ids: &mut Vec<String>, m: &Model, on: bool, all: &[(Model, bool)]) {
    ids.retain(|i| *i != m.id && !(on && m.base && all.iter().any(|o| o.0.base && o.0.id == *i)));
    if on {
        ids.push(m.id.clone());
    }
}

pub fn look(ids: &[String]) -> Result<Vec<Change>, String> {
    models::look(OCR, &ids.iter().map(String::as_str).collect::<Vec<_>>())
}

/// Written when the launcher last asked.
fn stamp() -> PathBuf {
    dirs::state().join("models")
}

fn due() -> u64 {
    let last = std::fs::metadata(stamp()).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    last.map_or(0, |t| (t.as_secs() + DAY).min(time::now() + DAY))
}

/// Have the launcher ask as soon as it hears that it should.
pub fn soon() {
    let _ = std::fs::remove_file(stamp());
}

/// When the launcher asks for better models, once that was looked up.
#[derive(Default)]
pub struct Auto {
    next: Option<u64>,
    asking: bool,
}

impl App {
    /// Look for better models once a day, and have them in place of what is
    /// here. Gives after how many milliseconds to come back.
    pub fn keep_models(&mut self) -> Option<u32> {
        let s = &self.world.set;
        if !ocr_enabled(s) || !prefs::on(s, AUTO) || !prefs::on(s, ON) || desk::pretending() {
            self.models.next = None;
            return None;
        }
        if self.models.asking {
            return None;
        }
        let now = time::now();
        let next = *self.models.next.get_or_insert_with(due);
        if now < next {
            return Some((next - now) as u32 * 1000);
        }
        self.models.asking = true;
        let ids = chosen(s);
        self.kit.work.apart(move || {
            let r = look(&ids);
            if r.is_ok() {
                let _ = std::fs::write(stamp(), "");
            }
            let made: Vec<Change> = r.unwrap_or_default().into_iter().filter(|c| c.make(&mut |_| true).is_ok()).collect();
            Some(Box::new(move |a: &mut App| {
                a.models = Auto { next: Some(time::now() + DAY), asking: false };
                if !made.is_empty() {
                    let mut set = Settings::load();
                    if put(&mut set, &made) {
                        let _ = set.save();
                    }
                    a.reload();
                }
            }))
        });
        None
    }
}

/// Write down what took the place of what. False when all kept their names.
pub fn put(set: &mut Settings, made: &[Change]) -> bool {
    let old = chosen(set);
    let mut ids = old.clone();
    made.iter().for_each(|c| c.apply(&mut ids));
    let v = ids.join(", ");
    set.set(CHOSEN, Some(v.as_str()).filter(|v| !prefs::says_nothing(CHOSEN, v)));
    ids != old
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_for_all_and_others_along() {
        let all: Vec<(Model, bool)> = models::all(OCR).into_iter().map(|m| (m, true)).collect();
        let of = |id: &str| all.iter().find(|m| m.0.id == id).unwrap().0.clone();
        let mut ids = chosen(&Settings::default());
        assert!(ids.len() == 1 && of(&ids[0]).base, "the normal one is there and enough");
        choose(&mut ids, &of("cyrillic"), true, &all);
        choose(&mut ids, &of("exact"), true, &all);
        assert_eq!(ids, ["cyrillic", "exact"]);
        choose(&mut ids, &of("cyrillic"), false, &all);
        assert_eq!(ids, ["exact"]);
        choose(&mut ids, &of("exact"), false, &all);
        assert!(ids.is_empty());
    }

    #[test]
    fn a_better_one_takes_the_place() {
        let of = |id: &str| models::all(OCR).into_iter().find(|m| m.id == id).unwrap();
        let mut s = Settings::read("files.models = greek, quick\n");
        assert!(!put(&mut s, &[Change { to: of("greek"), from: None }]));
        assert!(put(&mut s, &[Change { to: of("exact"), from: Some("quick".into()) }]));
        assert_eq!(chosen(&s), ["greek", "exact"]);
    }
}

/// A Piper model is useful only when a local synthesizer is present. Never
/// download an executable or send the text to an online voice service.
pub fn piper_available() -> bool {
    static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AVAILABLE.get_or_init(|| engine::apps::runs("piper"))
}

pub fn can_speak(set: &Settings) -> bool {
    desk::system().speaks() || (prefs::on(set, TTS_ENABLED) && piper_available())
}

/// Called only on the slow lane, after the user requests speech. Use the
/// platform voice for languages not covered by the selected local voice.
pub fn speak(set: &Settings, language: &str, text: &str) -> Result<(), String> {
    if !desk::pretending() && prefs::on(set, TTS_ENABLED) && piper_available() {
        let ids = prefs::list(set, TTS_MODELS);
        for dir in models::chosen(models::TTS, &ids) {
            let voice = ml::tts::Voice::load_dir(&dir)?;
            let base = |s: &str| s.split(['_', '-']).next().unwrap_or_default().to_lowercase();
            if base(&voice.language) != base(language) {
                continue;
            }
            return play_voice(&voice, text);
        }
    }
    desk::system().speak(language, text)
}

fn play_voice(voice: &ml::tts::Voice, text: &str) -> Result<(), String> {
    use std::{
        io::Write,
        process::{Command, Stdio},
        sync::atomic::{AtomicU64, Ordering},
    };
    static ID: AtomicU64 = AtomicU64::new(0);
    let file = dirs::cache().join(format!("voice-{}-{}.wav", std::process::id(), ID.fetch_add(1, Ordering::Relaxed)));
    std::fs::File::create_new(&file).map_err(|e| e.to_string())?;
    let result = (|| {
        let mut proc = Command::new("piper")
            .arg("--model")
            .arg(&voice.model_path)
            .arg("--config")
            .arg(&voice.config_path)
            .arg("--output_file")
            .arg(&file)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| format!("Cannot start Piper: {e}"))?;
        let written = writeln!(proc.stdin.take().unwrap(), "{}", text.replace(['\n', '\r'], " "));
        let status = proc.wait().map_err(|e| e.to_string())?;
        if written.is_err() || !status.success() {
            return Err("Piper could not read this voice".into());
        }
        desk::system().play(&file)
    })();
    let _ = std::fs::remove_file(file);
    result
}
