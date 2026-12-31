//! State for the live Speech-to-Text tool: selectable audio sources, live
//! waveform buffer, committed segments, word-level interactive selection,
//! and streaming worker handle.

use crate::run::worker::{SttHandle, SttMsg};
use engine::models::Model;
use host::system::AudioSource;
use paint::canvas::Rect;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Instant;

/// One finalized speech segment with timestamps.
#[derive(Clone, Debug)]
pub struct Segment {
    pub start_ms: u64,
    pub _end_ms: u64,
    pub text: String,
}

/// Laid-out word box cached during draw for marquee drag selection.
#[derive(Clone, Debug)]
pub struct WordBox {
    pub global_idx: usize,
    pub rect: Rect,
}

pub struct State {
    /// Available audio sources (Microphone, System sound, Everything, active apps, extra mics).
    pub sources: Vec<AudioSource>,
    pub source_idx: usize,
    /// Downloaded TinyASR models available to pick from.
    pub downloaded: Vec<Model>,
    pub model_idx: usize,
    /// Languages declared by the active TinyASR model (populated from model metadata & worker Ready).
    pub langs: Vec<String>,
    pub lang_idx: usize,
    /// Direct input mode: hide launcher and type recognized speech into the focused app.
    pub direct_input: bool,
    pub initialized: bool,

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
    /// Selected global word indices across all committed segments.
    pub selected_words: Vec<usize>,
    /// Word bounding boxes from the latest frame for marquee drag-selection.
    pub word_boxes: Vec<WordBox>,
    pub stage_rect: Rect,
    pub drag_from: Option<(f32, f32)>,
    pub drag_to: Option<(f32, f32)>,
    pub scroll: f32,
    pub content_h: f32,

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
            downloaded: Vec::new(),
            model_idx: 0,
            langs: Vec::new(),
            lang_idx: 0,
            direct_input: false,
            initialized: false,
            listening: false,
            loading: false,
            started: None,
            elapsed_secs: 0,
            levels: vec![0.0; 28],
            segments: Vec::new(),
            partial: String::new(),
            selected_words: Vec::new(),
            word_boxes: Vec::new(),
            stage_rect: paint::canvas::rect(0.0, 0.0, 0.0, 0.0),
            drag_from: None,
            drag_to: None,
            scroll: 0.0,
            content_h: 0.0,
            status: "Ready".into(),
            error: None,
            session: None,
            rx: None,
        }
    }
}

impl State {
    /// True while actively recording in Direct Input dictation mode (so closing
    /// the launcher does not immediately kill the background dictation worker).
    pub fn direct_active(&self) -> bool {
        self.direct_input && (self.listening || self.loading)
    }

    pub fn active_source(&self) -> Option<&AudioSource> {
        self.sources.get(self.source_idx).or_else(|| self.sources.first())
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

    /// Flatten all committed segments into `(segment_index, global_word_index, word)`.
    pub fn all_words(&self) -> Vec<(usize, usize, &str)> {
        let mut out = Vec::new();
        let mut g = 0;
        for (si, seg) in self.segments.iter().enumerate() {
            for w in seg.text.split_whitespace() {
                out.push((si, g, w));
                g += 1;
            }
        }
        out
    }

    pub fn total_words(&self) -> usize {
        self.segments.iter().map(|s| s.text.split_whitespace().count()).sum()
    }

    /// Text currently selected by the user, or the full transcript if none selected.
    pub fn active_text(&self) -> String {
        let words = self.all_words();
        if !self.selected_words.is_empty() {
            let mut picked: Vec<&str> = Vec::new();
            for &(_, g, w) in &words {
                if self.selected_words.contains(&g) {
                    picked.push(w);
                }
            }
            if !picked.is_empty() {
                return picked.join(" ");
            }
        }
        let mut text: String = self.segments.iter().map(|s| s.text.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
        if !self.partial.trim().is_empty() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(self.partial.trim());
        }
        text
    }

    pub fn toggle_word(&mut self, idx: usize, additive: bool) {
        if additive {
            if let Some(p) = self.selected_words.iter().position(|&x| x == idx) {
                self.selected_words.remove(p);
            } else {
                self.selected_words.push(idx);
                self.selected_words.sort_unstable();
            }
        } else if self.selected_words == [idx] {
            self.selected_words.clear();
        } else {
            self.selected_words = vec![idx];
        }
    }

    pub fn toggle_segment(&mut self, seg_idx: usize, additive: bool) {
        let seg_words: Vec<usize> = self
            .all_words()
            .into_iter()
            .filter(|(si, _, _)| *si == seg_idx)
            .map(|(_, g, _)| g)
            .collect();
        if seg_words.is_empty() {
            return;
        }
        let all_selected = seg_words.iter().all(|g| self.selected_words.contains(g));
        if additive {
            if all_selected {
                self.selected_words.retain(|g| !seg_words.contains(g));
            } else {
                for g in seg_words {
                    if !self.selected_words.contains(&g) {
                        self.selected_words.push(g);
                    }
                }
                self.selected_words.sort_unstable();
            }
        } else if all_selected && self.selected_words.len() == seg_words.len() {
            self.selected_words.clear();
        } else {
            self.selected_words = seg_words;
        }
    }

    pub fn select_all(&mut self) {
        self.selected_words = (0..self.total_words()).collect();
    }

    pub fn clear_transcript(&mut self) {
        self.segments.clear();
        self.partial.clear();
        self.selected_words.clear();
        self.word_boxes.clear();
        self.scroll = 0.0;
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
