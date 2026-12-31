//! Actions and live event drainage for the Speech-to-Text tool.

use super::state::Segment;
use crate::desk;
use crate::item::{Act, Mode};
use crate::launcher::{App, act};
use crate::models::{self, STT_MODELS};
use crate::prefs;
use crate::run::worker::{self, SttMsg};
use engine::models::{self as catalog, STT};
use host::{Clip, Host};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Instant;

#[derive(Clone, Debug)]
pub enum SttAct {
    ToggleRecord,
    StopRecord,
    SelectSource(usize),
    RefreshSources,
    CycleModel,
    CycleLang,
    ToggleDirect,
    ToggleWord(usize),
    ToggleSegment(usize),
    SelectAll,
    Copy,
    Insert,
    Translate,
    Define,
    WebSearch,
    SaveLibrary,
    Speak,
    ClearTranscript,
    OpenModels,
}

/// Called when entering the Speech to text tool: refresh downloaded TinyASR models
/// and live audio capture sources (Mic, System, Everything, running apps).
pub fn prepare(a: &mut App) {
    if !a.tools.stt.initialized {
        a.tools.stt.direct_input = prefs::on(&a.world.set, "speech.direct");
        a.tools.stt.initialized = true;
    }
    refresh_models(a);
    refresh_sources(a);
}

fn refresh_models(a: &mut App) {
    let prev_id = a.tools.stt.active_model().map(|m| m.id.clone());
    let chosen = models::chosen_for(&a.world.set, STT_MODELS);
    let downloaded = catalog::downloaded(STT);
    a.tools.stt.downloaded = downloaded;
    if let Some(id) = prev_id.as_deref().or_else(|| chosen.first().map(String::as_str)) {
        if let Some(i) = a.tools.stt.downloaded.iter().position(|m| m.id == id) {
            a.tools.stt.model_idx = i;
        }
    }
    if a.tools.stt.model_idx >= a.tools.stt.downloaded.len() {
        a.tools.stt.model_idx = 0;
    }
    sync_langs_from_model(a);
}

fn sync_langs_from_model(a: &mut App) {
    let Some(m) = a.tools.stt.active_model().cloned() else {
        a.tools.stt.langs.clear();
        a.tools.stt.lang_idx = 0;
        return;
    };
    let mut langs = m.languages().to_vec();
    if langs.is_empty() {
        // Infer language codes from TinyASR pack id (e.g. `tinyasr-en-es-it-pt`).
        if let Some(rest) = m.id.strip_prefix("tinyasr-") {
            langs = rest.split('-').filter(|s| s.len() <= 3 && !s.is_empty()).map(String::from).collect();
        }
    }
    if langs.is_empty() {
        langs.push("en".into());
    }
    if a.tools.stt.langs != langs {
        a.tools.stt.langs = langs;
        a.tools.stt.lang_idx = 0;
    }
}

pub fn refresh_sources(a: &mut App) {
    let prev_id = a.tools.stt.active_source().map(|s| s.id.clone());
    let default_pref = prefs::get(&a.world.set, "speech.source").to_string();
    let wake = a.kit.work.waker();
    a.kit.work.apart(move || {
        let sources = desk::system().audio_sources();
        Some(Box::new(move |a: &mut App| {
            a.tools.stt.sources = sources;
            if let Some(id) = &prev_id {
                if let Some(i) = a.tools.stt.sources.iter().position(|s| &s.id == id) {
                    a.tools.stt.source_idx = i;
                }
            } else if let Some(i) = a.tools.stt.sources.iter().position(|s| s.name.eq_ignore_ascii_case(&default_pref)) {
                a.tools.stt.source_idx = i;
            }
            if a.tools.stt.source_idx >= a.tools.stt.sources.len() {
                a.tools.stt.source_idx = 0;
            }
            a.dirty = true;
            wake();
        }))
    });
}

pub fn run(a: &mut App, what: SttAct, host: &mut dyn Host) {
    match what {
        SttAct::ToggleRecord => {
            if a.tools.stt.listening || a.tools.stt.loading {
                stop(a, host);
            } else {
                start(a, host);
            }
        }
        SttAct::StopRecord => stop(a, host),
        SttAct::SelectSource(i) => {
            if i < a.tools.stt.sources.len() {
                let was_live = a.tools.stt.listening || a.tools.stt.loading;
                if was_live {
                    stop_silent(a);
                }
                a.tools.stt.source_idx = i;
                a.tools.stt.error = None;
                if was_live {
                    start(a, host);
                }
                a.dirty = true;
            }
        }
        SttAct::RefreshSources => {
            refresh_models(a);
            refresh_sources(a);
            a.tell("Refreshed audio sources");
        }
        SttAct::CycleModel => {
            if a.tools.stt.downloaded.len() > 1 {
                let was_live = a.tools.stt.listening || a.tools.stt.loading;
                if was_live {
                    stop_silent(a);
                }
                a.tools.stt.model_idx = (a.tools.stt.model_idx + 1) % a.tools.stt.downloaded.len();
                sync_langs_from_model(a);
                if was_live {
                    start(a, host);
                }
                a.dirty = true;
            }
        }
        SttAct::CycleLang => {
            if a.tools.stt.langs.len() > 1 {
                let was_live = a.tools.stt.listening || a.tools.stt.loading;
                if was_live {
                    stop_silent(a);
                }
                a.tools.stt.lang_idx = (a.tools.stt.lang_idx + 1) % a.tools.stt.langs.len();
                if was_live {
                    start(a, host);
                }
                a.dirty = true;
            }
        }
        SttAct::ToggleDirect => {
            a.tools.stt.direct_input = !a.tools.stt.direct_input;
            a.tell(if a.tools.stt.direct_input {
                "Direct input ON: hides launcher while listening and types into focused input"
            } else {
                "Direct input OFF: keeps live transcript inside Zeph"
            });
            a.dirty = true;
        }
        SttAct::ToggleWord(i) => {
            let additive = a.mods.ctrl || a.mods.shift;
            a.tools.stt.toggle_word(i, additive);
            a.dirty = true;
        }
        SttAct::ToggleSegment(si) => {
            let additive = a.mods.ctrl || a.mods.shift;
            a.tools.stt.toggle_segment(si, additive);
            a.dirty = true;
        }
        SttAct::SelectAll => {
            a.tools.stt.select_all();
            a.dirty = true;
        }
        SttAct::Copy => {
            let text = a.tools.stt.active_text();
            if text.is_empty() {
                a.tell("No transcript text to copy");
            } else {
                act::run(a, Act::CopyStay(text), host);
            }
        }
        SttAct::Insert => {
            let text = a.tools.stt.active_text();
            if text.is_empty() {
                a.tell("No transcript text to insert");
                return;
            }
            host.copy(&Clip::Text(text.clone()));
            a.want_hide = true;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(160));
                let _ = desk::system().type_text(&text);
            });
        }
        SttAct::Translate => {
            let text = a.tools.stt.active_text();
            if text.is_empty() {
                a.tell("No text to translate");
            } else {
                if !a.tools.stt.direct_active() {
                    stop_silent(a);
                }
                a.show_text(Mode::Translate, &text.replace('\n', " "));
            }
        }
        SttAct::Define => {
            let text = a.tools.stt.active_text();
            let word = text.split_whitespace().next().unwrap_or("").trim_matches(|c: char| !c.is_alphanumeric());
            if word.is_empty() {
                a.tell("No word to look up");
            } else {
                if !a.tools.stt.direct_active() {
                    stop_silent(a);
                }
                a.show_text(Mode::Dictionary, word);
            }
        }
        SttAct::WebSearch => {
            let text = a.tools.stt.active_text();
            if text.is_empty() {
                a.tell("No text to search");
            } else {
                if !a.tools.stt.direct_active() {
                    stop_silent(a);
                }
                a.show_text(Mode::Web, &text.replace('\n', " "));
            }
        }
        SttAct::SaveLibrary => {
            let text = a.tools.stt.active_text();
            if text.is_empty() {
                a.tell("No text to save");
            } else {
                act::run(a, Act::Name(text), host);
            }
        }
        SttAct::Speak => {
            let text = a.tools.stt.active_text();
            if text.is_empty() {
                a.tell("No text to read aloud");
            } else {
                let lang = a.tools.stt.active_lang();
                let lang_static: &'static str = match lang.as_str() {
                    "fa" => "fa",
                    "ar" => "ar",
                    "de" => "de",
                    "fr" => "fr",
                    "es" => "es",
                    "ru" => "ru",
                    "ja" => "ja",
                    "zh" => "zh",
                    "ko" => "ko",
                    _ => "en",
                };
                act::run(a, Act::Speak(lang_static, text), host);
            }
        }
        SttAct::ClearTranscript => {
            a.tools.stt.clear_transcript();
            a.dirty = true;
        }
        SttAct::OpenModels => {
            act::run(a, Act::Settings("stt-models".into()), host);
        }
    }
}

fn start(a: &mut App, host: &mut dyn Host) {
    refresh_models(a);
    let Some(model) = a.tools.stt.active_model().cloned() else {
        a.tools.stt.error = Some("Download a Telegram TinyASR model in Models → Speech to text first".into());
        a.dirty = true;
        return;
    };
    let Some(source) = a.tools.stt.active_source().cloned() else {
        a.tools.stt.error = Some("No audio source available".into());
        a.dirty = true;
        return;
    };
    let lang = a.tools.stt.active_lang();
    let direct = a.tools.stt.direct_input;
    let source_name = source.name.clone();
    let (tx, rx) = channel::<SttMsg>();
    let wake = a.kit.work.waker();

    match worker::start_stt(model.folder(), lang, source, move |msg| {
        if direct {
            if let SttMsg::Commit { text, .. } = &msg {
                let clean = text.trim();
                if !clean.is_empty() {
                    let to_type = format!("{clean} ");
                    std::thread::spawn(move || {
                        let _ = desk::system().type_text(&to_type);
                    });
                }
            }
        }
        let _ = tx.send(msg);
        wake();
    }) {
        Ok(handle) => {
            a.tools.stt.session = Some(Arc::new(handle));
            a.tools.stt.rx = Some(rx);
            a.tools.stt.loading = true;
            a.tools.stt.listening = false;
            a.tools.stt.started = Some(Instant::now());
            a.tools.stt.elapsed_secs = 0;
            a.tools.stt.levels.fill(0.03);
            a.tools.stt.partial.clear();
            a.tools.stt.error = None;
            a.tools.stt.status = format!("Loading TinyASR for {source_name}…");
            if direct {
                a.tell(format!("Listening ({source_name}) — reopen Zeph to stop"));
                a.want_hide = true;
            }
            let _ = host;
            a.dirty = true;
        }
        Err(e) => {
            a.tools.stt.error = Some(e);
            a.tools.stt.status = "Could not start capture".into();
            a.dirty = true;
        }
    }
}

pub fn stop(a: &mut App, host: &mut dyn Host) {
    if let Some(h) = a.tools.stt.session.take() {
        h.stop();
    }
    a.tools.stt.listening = false;
    a.tools.stt.loading = false;
    a.tools.stt.levels.fill(0.03);
    a.tools.stt.status = if a.tools.stt.segments.is_empty() && a.tools.stt.partial.is_empty() {
        "Ready".into()
    } else {
        format!("Finished · {} words", a.tools.stt.total_words())
    };
    if prefs::on(&a.world.set, "speech.auto_copy") {
        let text = a.tools.stt.active_text();
        if !text.is_empty() {
            host.copy(&Clip::Text(text));
            a.tell("Transcript copied");
        }
    }
    a.dirty = true;
}

pub fn stop_silent(a: &mut App) {
    if let Some(h) = a.tools.stt.session.take() {
        h.stop();
    }
    worker::stop_stt();
    crate::models::hub().unload(ml::Kind::Stt);
    sys::trim_memory();
    a.tools.stt.rx = None;
    a.tools.stt.listening = false;
    a.tools.stt.loading = false;
    a.tools.stt.levels.fill(0.03);
}

/// Drain pending live events from the in-process TinyASR threads into `App` state.
/// Called from `App::tick()` (never inside `draw()`) so each event triggers at most
/// one clean frame repaint without busy-looping.
pub fn drain_live(a: &mut App) {
    let mut changed = false;
    if a.tools.stt.listening || a.tools.stt.loading {
        if let Some(t0) = a.tools.stt.started {
            let secs = t0.elapsed().as_secs();
            if secs != a.tools.stt.elapsed_secs {
                a.tools.stt.elapsed_secs = secs;
                changed = true;
            }
        }
    }
    let msgs: Vec<SttMsg> = match a.tools.stt.rx.as_ref() {
        Some(rx) => rx.try_iter().collect(),
        None => {
            if changed {
                a.dirty = true;
            }
            return;
        }
    };
    if msgs.is_empty() {
        if changed {
            a.dirty = true;
        }
        return;
    }
    for msg in msgs {
        match msg {
            SttMsg::Ready { langs, active_lang } => {
                if !langs.is_empty() {
                    a.tools.stt.langs = langs;
                    if let Some(i) = a.tools.stt.langs.iter().position(|l| l == &active_lang) {
                        a.tools.stt.lang_idx = i;
                    }
                }
                a.tools.stt.loading = false;
                a.tools.stt.listening = true;
                let src = a.tools.stt.active_source().map_or("audio", |s| s.name.as_str());
                a.tools.stt.status = format!("Listening to {src} ({})", active_lang.to_uppercase());
                changed = true;
            }
            SttMsg::Level(rms) => {
                a.tools.stt.push_level(rms);
                changed = true;
            }
            SttMsg::Partial(text) => {
                a.tools.stt.partial = text;
                changed = true;
            }
            SttMsg::Commit { start_ms, end_ms, text } => {
                a.tools.stt.partial.clear();
                if !text.trim().is_empty() {
                    a.tools.stt.segments.push(Segment { start_ms, _end_ms: end_ms, text });
                }
                changed = true;
            }
            SttMsg::Replace(text) => {
                a.tools.stt.partial.clear();
                if !text.trim().is_empty() {
                    a.tools.stt.segments = vec![Segment {
                        start_ms: 0,
                        _end_ms: a.tools.stt.elapsed_secs * 1000,
                        text,
                    }];
                }
                changed = true;
            }
            SttMsg::Error(err) => {
                a.tools.stt.error = Some(err);
                a.tools.stt.loading = false;
                a.tools.stt.listening = false;
                a.tools.stt.session = None;
                a.tools.stt.rx = None;
                a.tools.stt.status = "Error".into();
                a.gives_back = true;
                changed = true;
            }
            SttMsg::Done => {
                a.tools.stt.loading = false;
                a.tools.stt.listening = false;
                a.tools.stt.session = None;
                a.tools.stt.rx = None;
                a.tools.stt.levels.fill(0.03);
                if !a.tools.stt.partial.trim().is_empty() {
                    let rem = std::mem::take(&mut a.tools.stt.partial);
                    a.tools.stt.segments.push(Segment {
                        start_ms: a.tools.stt.elapsed_secs * 1000,
                        _end_ms: a.tools.stt.elapsed_secs * 1000,
                        text: rem,
                    });
                }
                let n = a.tools.stt.total_words();
                a.tools.stt.status = if n > 0 { format!("Finished · {n} words") } else { "Ready".into() };
                a.gives_back = true;
                changed = true;
            }
        }
    }
    if changed {
        a.dirty = true;
    }
}
