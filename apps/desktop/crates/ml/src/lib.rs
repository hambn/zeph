//! Unified machine learning runtime and model hub.
//!
//! Loads and runs locally stored neural networks (starting with ONNX on CPU)
//! behind task-oriented modules so any crate can request OCR (and later STT,
//! TTS, embeddings, and other models) from one place.

mod hub;
pub mod ocr;
pub mod runtime;

pub use hub::{Hub, Kind, verify_ocr_dir};
