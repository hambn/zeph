//! Unified machine learning runtime and model hub.
//!
//! Loads and runs locally stored neural networks across tasks (OCR, STT via
//! Telegram TinyASR, TTS via Piper VITS voices) behind one central crate so
//! any tool or background worker can request models cleanly.

mod hub;
pub mod ocr;
pub mod runtime;
pub mod stt;
pub mod tts;

pub use hub::{Hub, Kind, verify_ocr_dir, verify_stt_dir, verify_tts_dir};
