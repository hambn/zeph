//! State for the live Speech-to-Text tool: selectable audio sources, live
//! waveform buffer, committed segments, selectable text document,
//! and streaming worker handle.

use crate::run::recording::{SttHandle, SttMsg};
use crate::ui::result::Document;
use engine::models::Model;
use host::system::AudioSource;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Instant;

/// One finalized speech segment with timestamps.
#[derive(Clone, Debug)]
pub struct Segment {
    pub _start_ms: u64,
    pub _end_ms: u64,
    pub text: String,
}

pub struct State {
    /// Available audio sources (Microphone, System sound, Everything, active apps, extra mics).
    pub sources: Vec<AudioSource>,
    pub source_idx: usize,
    pub source_request: u64,
    /// Downloaded TinyASR models available to pick from.
    pub downloaded: Vec<Model>,
    pub model_idx: usize,
    /// Languages declared by the active TinyASR model (populated from model metadata & worker Ready).
    pub langs: Vec<String>,
    pub lang_idx: usize,
    pub doc: Document,
    pub dictating: bool,
    pub session_start: usize,
    pub finishing: bool,
    pub copy_ready: bool,

    /// Live capture state.
    pub listening: bool,
    pub loading: bool,
    pub started: Option<Instant>,
    pub elapsed_secs: u64,
    /// Rolling RMS audio levels (`0.0..=1.0`) for the 28-bar waveform visualizer.
    pub levels: Vec<f32>,
    /// Committed finalized segments.
    pub segments: Vec<Segment>,
    /// Live interim (non-final) words currently being spoken.
    pub partial: String,
    pub status: String,
    pub error: Option<String>,
    pub session: Option<Arc<SttHandle>>,
    pub rx: Option<Receiver<SttMsg>>,
}

impl Default for State {
    fn default() -> State {
        State {
            sources: Vec::new(),
            source_idx: 0,
            source_request: 0,
            downloaded: Vec::new(),
            model_idx: 0,
            langs: Vec::new(),
            lang_idx: 0,
            dictating: false,
            session_start: 0,
            finishing: false,
            copy_ready: false,
            doc: Document::default(),
            listening: false,
            loading: false,
            started: None,
            elapsed_secs: 0,
            levels: vec![0.0; 28],
            segments: Vec::new(),
            partial: String::new(),
            status: "Ready".into(),
            error: None,
            session: None,
            rx: None,
        }
    }
}

impl State {
    pub fn active_source(&self) -> Option<&AudioSource> {
        self.sources.get(self.source_idx)
    }

    pub fn active_model(&self) -> Option<&Model> {
        self.downloaded.get(self.model_idx).or_else(|| self.downloaded.first())
    }

    pub fn active_lang(&self) -> String {
        self.langs.get(self.lang_idx).cloned().unwrap_or_default()
    }

    /// Push a new audio level sample into the rolling 28-bar waveform meter.
    pub fn push_level(&mut self, rms: f32) {
        let boosted = (rms * 5.5).sqrt().clamp(0.03, 1.0);
        if self.levels.len() >= 28 {
            self.levels.remove(0);
        }
        self.levels.push(boosted);
    }

    pub fn total_words(&self) -> usize {
        self.segments.iter().map(|s| s.text.split_whitespace().count()).sum()
    }

    pub fn finished_text(&self) -> String {
        self.segments.get(self.session_start..).unwrap_or_default().iter().map(|s| s.text.trim()).collect::<Vec<_>>().join(" ")
    }
    pub fn active_text(&self) -> String {
        self.doc.active().to_owned()
    }
    pub fn update_document(&mut self) {
        let mut text = self.segments.iter().map(|s| s.text.trim()).collect::<Vec<_>>().join(" ");
        if !self.partial.is_empty() {
            if !text.is_empty() {
                text.push(' ')
            }
            text.push_str(&self.partial);
        }
        self.doc.set(text);
    }

    pub fn clear_transcript(&mut self) {
        self.segments.clear();
        self.partial.clear();
        self.doc = Document::default();
        self.error = None;
        if !self.listening {
            self.elapsed_secs = 0;
            self.status = "Ready".into();
        }
    }
}

/// Format milliseconds as `M:SS`.
pub fn fmt_time(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}
