//! Central manager for loading, caching, and unloading ML models across tasks.

use crate::ocr::{Eyes, Reader};
use crate::stt::SttModel;
use crate::tts::Voice;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Categories of local ML models managed by [`Hub`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Ocr,
    Stt,
    Tts,
    Embed,
}

impl Kind {
    /// Directory / catalog key for this model kind.
    pub const fn id(self) -> &'static str {
        match self {
            Kind::Ocr => "ocr",
            Kind::Stt => "stt",
            Kind::Tts => "tts",
            Kind::Embed => "embed",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Kind::Ocr => "OCR",
            Kind::Stt => "Speech to text",
            Kind::Tts => "Text to speech",
            Kind::Embed => "Embeddings",
        }
    }
}

struct Loaded<T> {
    folders: Vec<PathBuf>,
    model: Arc<T>,
    bytes: usize,
}

/// Thread-safe model cache shared across tools and background workers.
#[derive(Default)]
pub struct Hub {
    ocr: Mutex<Option<Loaded<Eyes>>>,
    stt: Mutex<Option<Loaded<SttModel>>>,
    tts: Mutex<Option<Loaded<Voice>>>,
}

impl Hub {
    pub const fn new() -> Hub {
        Hub {
            ocr: Mutex::new(None),
            stt: Mutex::new(None),
            tts: Mutex::new(None),
        }
    }

    /// Returns a cached OCR pipeline for `folders`, loading it on first use or
    /// when the selected model folders change.
    pub fn ocr(&self, folders: &[PathBuf]) -> Result<Arc<Eyes>, String> {
        if folders.is_empty() {
            return Err("No OCR model is selected".into());
        }
        {
            let guard = self.ocr.lock().unwrap();
            if let Some(loaded) = guard.as_ref() && loaded.folders == folders {
                return Ok(loaded.model.clone());
            }
        }
        let (eyes, bytes) = load_ocr_with_bytes(folders)?;
        let eyes = Arc::new(eyes);
        let mut guard = self.ocr.lock().unwrap();
        *guard = Some(Loaded { folders: folders.to_vec(), model: eyes.clone(), bytes });
        Ok(eyes)
    }

    /// Returns a cached TinyASR STT model for `folder`, loading on first use.
    pub fn stt(&self, folder: &Path) -> Result<Arc<SttModel>, String> {
        let key = vec![folder.to_path_buf()];
        {
            let guard = self.stt.lock().unwrap();
            if let Some(loaded) = guard.as_ref() && loaded.folders == key {
                return Ok(loaded.model.clone());
            }
        }
        let model = SttModel::load_dir(folder)?;
        let bytes = model.bytes();
        let model = Arc::new(model);
        let mut guard = self.stt.lock().unwrap();
        *guard = Some(Loaded { folders: key, model: model.clone(), bytes });
        Ok(model)
    }

    /// Returns a cached TTS voice descriptor for `folder`.
    pub fn tts(&self, folder: &Path) -> Result<Arc<Voice>, String> {
        let key = vec![folder.to_path_buf()];
        {
            let guard = self.tts.lock().unwrap();
            if let Some(loaded) = guard.as_ref() && loaded.folders == key {
                return Ok(loaded.model.clone());
            }
        }
        let voice = Voice::load_dir(folder)?;
        let bytes = voice.bytes;
        let voice = Arc::new(voice);
        let mut guard = self.tts.lock().unwrap();
        *guard = Some(Loaded { folders: key, model: voice.clone(), bytes });
        Ok(voice)
    }

    /// Unloads the cached model for `kind`. Returns true if one was loaded.
    pub fn unload(&self, kind: Kind) -> bool {
        match kind {
            Kind::Ocr => self.ocr.lock().unwrap().take().is_some(),
            Kind::Stt => self.stt.lock().unwrap().take().is_some(),
            Kind::Tts => self.tts.lock().unwrap().take().is_some(),
            Kind::Embed => false,
        }
    }

    /// Unloads every cached model to return memory to the OS.
    pub fn clear(&self) -> bool {
        let a = self.unload(Kind::Ocr);
        let b = self.unload(Kind::Stt);
        let c = self.unload(Kind::Tts);
        a || b || c
    }

    /// Approximate weight bytes currently kept loaded across all cached models.
    pub fn bytes(&self) -> usize {
        self.ocr.lock().unwrap().as_ref().map_or(0, |l| l.bytes)
            + self.stt.lock().unwrap().as_ref().map_or(0, |l| l.bytes)
            + self.tts.lock().unwrap().as_ref().map_or(0, |l| l.bytes)
    }

    /// Whether a model of `kind` is currently kept in memory.
    pub fn is_loaded(&self, kind: Kind) -> bool {
        match kind {
            Kind::Ocr => self.ocr.lock().unwrap().is_some(),
            Kind::Stt => self.stt.lock().unwrap().is_some(),
            Kind::Tts => self.tts.lock().unwrap().is_some(),
            Kind::Embed => false,
        }
    }
}

/// Verify that a staged OCR model directory contains a valid detector,
/// recognizer, and matching dictionary that Zeph's runtime can actually execute.
pub fn verify_ocr_dir(dir: &Path) -> Result<(), String> {
    let read_file = |name: &str| std::fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"));
    let finder = read_file("find.onnx")?;
    let net = read_file("read.onnx")?;
    let signs_raw = read_file("signs.yml")?;
    let signs = String::from_utf8_lossy(&signs_raw).into_owned();
    let reader = Reader::new(&net, &signs)?;
    reader.verify()?;
    let _ = Eyes::new(&finder, vec![reader])?;
    Ok(())
}

/// Verify that a staged STT model directory loads cleanly in TinyASR.
pub fn verify_stt_dir(dir: &Path) -> Result<(), String> {
    crate::stt::verify_dir(dir)
}

/// Verify that a staged TTS voice directory is a valid Piper VITS ONNX bundle.
pub fn verify_tts_dir(dir: &Path) -> Result<(), String> {
    crate::tts::verify_dir(dir)
}

/// Loads an [`Eyes`] OCR pipeline from one or more model folders, returning
/// the pipeline along with the total weight bytes read.
fn load_ocr_with_bytes(folders: &[PathBuf]) -> Result<(Eyes, usize), String> {
    if folders.is_empty() {
        return Err("No OCR model folders provided".into());
    }
    let read_file = |dir: &Path, name: &str| std::fs::read(dir.join(name)).map_err(|e| format!("{}: {e}", dir.join(name).display()));
    let finder_dir = folders.iter().find(|d| d.join("find.onnx").is_file()).ok_or_else(|| "None of the selected OCR models include a text detector (find.onnx)".to_string())?;
    let finder = read_file(finder_dir, "find.onnx")?;
    let mut bytes = finder.len();
    let mut readers = Vec::with_capacity(folders.len());
    for dir in folders {
        let net = read_file(dir, "read.onnx")?;
        let signs_raw = read_file(dir, "signs.yml")?;
        bytes += net.len() + signs_raw.len();
        let signs = String::from_utf8_lossy(&signs_raw).into_owned();
        readers.push(Reader::new(&net, &signs)?);
    }
    Ok((Eyes::new(&finder, readers)?, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_ids_match_catalog_keys() {
        assert_eq!(Kind::Ocr.id(), "ocr");
        assert_eq!(Kind::Stt.id(), "stt");
        assert_eq!(Kind::Tts.id(), "tts");
        assert_eq!(Kind::Embed.id(), "embed");
    }

    #[test]
    fn empty_folders_reports_error() {
        let hub = Hub::new();
        assert!(!hub.is_loaded(Kind::Ocr));
        assert!(!hub.is_loaded(Kind::Stt));
        assert!(!hub.is_loaded(Kind::Tts));
        assert!(hub.ocr(&[]).is_err());
        assert!(!hub.clear());
    }
}
