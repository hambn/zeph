//! Actions and live event drainage for the Speech-to-Text tool.

use super::state::Segment;
use crate::desk;
use crate::item::{Act, Mode};
use crate::launcher::{App, act};
use crate::models::{self, STT_MODELS};
use crate::prefs;
use crate::run::recording::{self, SttMsg};
use engine::models::{self as catalog, STT};
use host::{Clip, Host};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Instant;

#[derive(Clone, Debug)]
pub enum SttAct {
    ToggleRecord,
    StopRecord,
    SelectSource(String),
    RefreshSources,
    Model(usize),
    Language(usize),
    SelectAll,
    Copy,
    CopyClose,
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
    if a.tools.stt.session.is_some() {
        return;
    }
    a.tools.stt.downloaded.clear();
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
    let mut langs: Vec<String> = m.languages().iter().map(|l| engine::net::language(l).map_or_else(|| l.clone(), |(_, code)| code.to_owned())).collect();
    if m.id.starts_with("tinyasr-en-") && !langs.iter().any(|l| l == "en") && !langs.is_empty() {
        langs.push("en".into());
    }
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
    a.tools.stt.source_request = a.tools.stt.source_request.wrapping_add(1);
    let request = a.tools.stt.source_request;
    let prev_id = a.tools.stt.active_source().map(|s| s.id.clone());
    let default_pref = prefs::get(&a.world.set, "speech.source").to_string();
    let wake = a.kit.work.waker();
    a.kit.work.apart(move || {
        let sources = desk::system().audio_sources();
        Some(Box::new(move |a: &mut App| {
            if request != a.tools.stt.source_request || a.tools.stt.session.is_some() || a.mode != Mode::Stt {
                return;
            }
            let selected = sources.iter().position(|s| prev_id.as_ref().map_or_else(|| s.name.eq_ignore_ascii_case(&default_pref), |id| *id == s.id));
            a.tools.stt.source_idx = selected.unwrap_or(sources.len());
            a.tools.stt.error = selected.is_none().then(|| "Input unavailable. Choose another source.".into());
            a.tools.stt.sources = sources;
            a.dirty = true;
            wake();
        }))
    });
}

pub fn run(a: &mut App, what: SttAct, host: &mut dyn Host) {
    if a.tools.stt.finishing {
        a.tell("Finishing transcript…");
        return;
    }
    match what {
        SttAct::ToggleRecord => {
            if a.tools.stt.listening || a.tools.stt.loading {
                stop(a, host);
            } else {
                start(a, false);
            }
        }
        SttAct::StopRecord => stop(a, host),
        SttAct::SelectSource(id) => {
            if let Some(i) = a.tools.stt.sources.iter().position(|s| s.id == id) {
                a.tools.stt.source_idx = i;
                a.tools.stt.error = None;
                a.dirty = true;
            } else {
                a.tell("That input is no longer available");
            }
        }
        SttAct::RefreshSources => {
            refresh_models(a);
            refresh_sources(a);
            a.tell("Refreshed audio sources");
        }
        SttAct::Model(i) => {
            if i < a.tools.stt.downloaded.len() {
                a.tools.stt.model_idx = i;
                sync_langs_from_model(a);
                a.dirty = true;
            }
        }
        SttAct::Language(i) => {
            if i < a.tools.stt.langs.len() {
                a.tools.stt.lang_idx = i;
                a.dirty = true;
            }
        }
        SttAct::SelectAll => {
            a.tools.stt.doc.all();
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
        SttAct::CopyClose => {
            let text = a.tools.stt.active_text();
            if text.is_empty() {
                a.tell("No transcript text to copy");
                return;
            }
            // Do not inject text into an arbitrary window after a fixed delay.
            act::run(a, Act::Copy(Clip::Text(text)), host);
        }
        SttAct::Translate => {
            let text = a.tools.stt.active_text();
            if text.is_empty() {
                a.tell("No text to translate");
            } else {
                stop_silent(a);
                a.show_text(Mode::Translate, &text.replace('\n', " "));
            }
        }
        SttAct::Define => {
            let text = a.tools.stt.active_text();
            let word = text.split_whitespace().next().unwrap_or("").trim_matches(|c: char| !c.is_alphanumeric());
            if word.is_empty() {
                a.tell("No word to look up");
            } else {
                stop_silent(a);
                a.show_text(Mode::Dictionary, word);
            }
        }
        SttAct::WebSearch => {
            let text = a.tools.stt.active_text();
            if text.is_empty() {
                a.tell("No text to search");
            } else {
                stop_silent(a);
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
                let lang_static = engine::net::language(&lang).map_or("en", |(_, code)| code);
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

/// Quick dictation always uses the microphone, never a previously selected
/// system or application stream. Keep the normal transcript intact.
pub fn dictate(a: &mut App) {
    start(a, true);
}

fn start(a: &mut App, dictating: bool) {
    if !models::stt_enabled(&a.world.set) || a.mode != Mode::Stt {
        return;
    }
    if a.tools.stt.downloaded.is_empty() {
        refresh_models(a);
    }
    let Some(model) = a.tools.stt.active_model().cloned() else {
        a.tools.stt.error = Some("Choose a speech model first".into());
        a.dirty = true;
        return;
    };
    let input = if dictating {
        Some(host::system::AudioSource {
            id: "mic:default".into(),
            name: "Microphone".into(),
            detail: String::new(),
            kind: host::system::AudioSourceKind::Mic,
            device: None,
            stream_index: None,
        })
    } else {
        a.tools.stt.active_source().cloned()
    };
    let Some(source) = input else {
        a.tools.stt.error = Some("Choose an input or refresh the list".into());
        a.dirty = true;
        return;
    };
    let lang = a.tools.stt.active_lang();
    let source_name = source.name.clone();
    let (tx, rx) = channel::<SttMsg>();
    let wake = a.kit.work.waker();

    match recording::start_stt(model.folder(), lang, source, move |msg| {
        let _ = tx.send(msg);
        wake();
    }) {
        Ok(handle) => {
            a.tools.stt.dictating = dictating;
            a.tools.stt.session_start = a.tools.stt.segments.len();
            a.tools.stt.doc.selection = 0..0;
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
            a.dirty = true;
        }
        Err(e) => {
            a.tools.stt.error = Some(e);
            a.tools.stt.status = "Could not start capture".into();
            a.dirty = true;
        }
    }
}

pub fn stop(a: &mut App, _: &mut dyn Host) {
    if let Some(h) = &a.tools.stt.session {
        h.stop();
        a.tools.stt.finishing = true;
        a.tools.stt.status = "Finishing transcript…".into();
        a.dirty = true;
    }
}

pub fn stop_silent(a: &mut App) {
    if let Some(h) = a.tools.stt.session.take() {
        h.stop();
    }
    a.tools.stt.dictating = false;
    a.tools.stt.finishing = false;
    a.tools.stt.copy_ready = false;
    a.tools.stt.rx = None;
    a.tools.stt.source_request = a.tools.stt.source_request.wrapping_add(1);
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
    let mut edited = false;
    for msg in msgs {
        edited |= !matches!(msg, SttMsg::Level(_) | SttMsg::Ready { .. });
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
                    a.tools.stt.segments.push(Segment { _start_ms: start_ms, _end_ms: end_ms, text });
                }
                changed = true;
            }
            SttMsg::Replace(text) => {
                a.tools.stt.partial.clear();
                a.tools.stt.doc.selection = 0..0;
                if !text.trim().is_empty() {
                    a.tools.stt.segments.truncate(a.tools.stt.session_start);
                    a.tools.stt.segments.push(Segment { _start_ms: 0, _end_ms: a.tools.stt.elapsed_secs * 1000, text });
                }
                changed = true;
            }
            SttMsg::Error(err) => {
                a.tools.stt.finishing = false;
                a.tools.stt.dictating = false;
                a.tell(err.clone());
                a.tools.stt.error = Some(err);
                a.tools.stt.loading = false;
                a.tools.stt.listening = false;
                a.tools.stt.session = None;
                a.tools.stt.rx = None;
                a.tools.stt.status = "Error".into();
                a.gives_back = true;
                changed = true;
                break;
            }
            SttMsg::Done => {
                a.tools.stt.copy_ready = a.tools.stt.finishing && (a.tools.stt.dictating || prefs::on(&a.world.set, "speech.auto_copy"));
                if !a.tools.stt.copy_ready {
                    a.tools.stt.dictating = false;
                }
                a.tools.stt.finishing = false;
                a.tools.stt.loading = false;
                a.tools.stt.listening = false;
                a.tools.stt.session = None;
                a.tools.stt.rx = None;
                a.tools.stt.levels.fill(0.03);
                if !a.tools.stt.partial.trim().is_empty() {
                    let rem = std::mem::take(&mut a.tools.stt.partial);
                    a.tools.stt.segments.push(Segment { _start_ms: a.tools.stt.elapsed_secs * 1000, _end_ms: a.tools.stt.elapsed_secs * 1000, text: rem });
                }
                let n = a.tools.stt.total_words();
                a.tools.stt.status = if n > 0 { format!("Finished · {n} words") } else { "Ready".into() };
                a.gives_back = true;
                changed = true;
            }
        }
    }
    if edited {
        a.tools.stt.update_document();
    }
    if changed {
        a.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stop_waits_for_final_words_and_keeps_prior_recordings() {
        crate::desk::pretend();
        let Some(fonts) = paint::text::Fonts::load(None) else { return };
        let mut a = App::new(fonts, Arc::new(|| {}));
        let (tx, rx) = channel();
        a.tools.stt.rx = Some(rx);
        a.tools.stt.segments.push(Segment { _start_ms: 0, _end_ms: 10, text: "first recording".into() });
        a.tools.stt.session_start = 1;
        a.tools.stt.dictating = true;
        a.tools.stt.finishing = true;
        tx.send(SttMsg::Partial("unfinished".into())).unwrap();
        drain_live(&mut a);
        assert!(!a.tools.stt.copy_ready);
        tx.send(SttMsg::Replace("final words".into())).unwrap();
        tx.send(SttMsg::Done).unwrap();
        drain_live(&mut a);
        assert!(a.tools.stt.copy_ready);
        assert_eq!(a.tools.stt.finished_text(), "final words");
        assert_eq!(a.tools.stt.active_text(), "first recording final words");
        assert!(a.tools.stt.rx.is_none());
    }
}
