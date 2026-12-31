//! Speech-to-text (STT) backed by Telegram's zero-dependency INT4 Zipformer /
//! Zapformer transducer runtime (`tinyasr`) with Silero VAD.

mod tinyasr;

use std::path::{Path, PathBuf};

/// Expected audio sample rate for all STT input (mono f32 in `[-1.0, 1.0]`).
pub const SAMPLE_RATE: u32 = tinyasr::SAMPLE_RATE;

/// A recognized word with timestamps (seconds from stream start).
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub start: f32,
    pub end: f32,
    pub join: bool,
}

impl From<tinyasr::Word> for Word {
    fn from(w: tinyasr::Word) -> Word {
        Word { text: w.text, start: w.start, end: w.end, join: w.join }
    }
}

/// Format a slice of recognized words cleanly (respecting `join` for CJK / Khmer).
pub fn join_words(words: &[Word]) -> String {
    let mut out = String::new();
    for w in words {
        if w.text.is_empty() {
            continue;
        }
        if !out.is_empty() && !w.join {
            out.push(' ');
        }
        out.push_str(&w.text);
    }
    out
}

/// Streaming recognition event emitted as live audio is pushed.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Finalized sentence / segment words that will not change.
    Commit(Vec<Word>),
    /// Full replacement of committed words at stream finish (when paragraphing is active).
    Replace(Vec<Word>),
    /// Live interim text (not final yet).
    Partial(String),
}

/// A loaded TinyASR model bundle ready to create streaming or offline sessions.
pub struct SttModel {
    inner: tinyasr::Models,
    bytes: usize,
}

impl SttModel {
    /// Load a TinyASR model from a local folder containing:
    /// - `model.tzf` or `model.tzf.gz` (or any `*.tzf` / `*.tzf.gz`)
    /// - `silero_vad.onnx` or `silero_vad.onnx.gz`
    pub fn load_dir(dir: &Path) -> Result<SttModel, String> {
        let mut asr_path = find_file(dir, &["model.tzf", "model.tzf.gz"], &[".tzf", ".tzf.gz"])
            .ok_or_else(|| format!("Missing TinyASR model (.tzf or .tzf.gz) in {}", dir.display()))?;
        let mut vad_path = find_file(dir, &["silero_vad.onnx", "silero_vad.onnx.gz"], &["vad.onnx", "vad.onnx.gz"])
            .ok_or_else(|| format!("Missing Silero VAD (silero_vad.onnx) in {}", dir.display()))?;

        // Unpack .gz files once beside themselves so subsequent loads stream
        // tensor-by-tensor straight off disk via `load_file` (lower peak RAM & faster).
        if let Some(unpacked) = maybe_unpack_gz(&asr_path, 160 << 20) {
            asr_path = unpacked;
        }
        if let Some(unpacked) = maybe_unpack_gz(&vad_path, 32 << 20) {
            vad_path = unpacked;
        }

        let (mut inner, bytes) = if !asr_path.to_string_lossy().ends_with(".gz") && !vad_path.to_string_lossy().ends_with(".gz") {
            let size = std::fs::metadata(&asr_path).map_or(0, |m| m.len() as usize)
                + std::fs::metadata(&vad_path).map_or(0, |m| m.len() as usize);
            let m = tinyasr::Models::load_file(&asr_path, &vad_path)
                .map_err(|e| format!("TinyASR load failed: {e}"))?;
            (m, size)
        } else {
            let vad_raw = read_maybe_gz(&vad_path, 32 << 20)?;
            let asr_raw = read_maybe_gz(&asr_path, 160 << 20)?;
            let size = asr_raw.len() + vad_raw.len();
            let m = tinyasr::Models::load(tinyasr::Files { asr: &asr_raw, vad: &vad_raw })
                .map_err(|e| format!("TinyASR load failed: {e}"))?;
            (m, size)
        };

        // Keep thread count conservative (max 2) so live STT never starves the UI thread.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().clamp(1, 2));
        inner.set_threads(threads);

        if let Some(par_path) = find_file(dir, &["tinypar.tpar", "tinypar.tpar.gz"], &[".tpar", ".tpar.gz"]) {
            if let Ok(par_raw) = read_maybe_gz(&par_path, 16 << 20) {
                let _ = inner.set_para(Some(&par_raw));
            }
        }

        Ok(SttModel { inner, bytes })
    }

    /// Language codes supported by this loaded model (e.g. `["en", "es", "it", "pt"]`).
    pub fn langs(&self) -> Vec<String> {
        self.inner.langs().into_iter().map(String::from).collect()
    }

    /// Approximate model weight bytes in RAM.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Start a live streaming recognition session for `lang` (defaults to the
    /// model's first language when `lang` is empty or unsupported).
    pub fn stream(&self, lang: &str) -> Result<SttStream<'_>, String> {
        let pick = self.pick_lang(lang)?;
        let started = std::time::Instant::now();
        let opts = tinyasr::Options {
            clock: Some(Box::new(move || started.elapsed().as_secs_f64())),
            beam: 1,
            low_cpu: true,
            ..tinyasr::Options::default()
        };
        let session = tinyasr::Session::new(&self.inner, &pick, opts)?;
        Ok(SttStream { session, lang: pick })
    }

    /// Transcribe a complete 16 kHz mono f32 buffer offline.
    pub fn transcribe(&self, lang: &str, samples: &[f32]) -> Result<Vec<Word>, String> {
        let pick = self.pick_lang(lang)?;
        let mut tx = tinyasr::Transcription::new(&self.inner, &pick, tinyasr::DEFAULT_BEAM)?;
        tx.push(samples);
        tx.finish();
        let mut out = Vec::new();
        for piece in tx {
            out.extend(piece.into_iter().map(Word::from));
        }
        Ok(out)
    }

    fn pick_lang(&self, requested: &str) -> Result<String, String> {
        let langs = self.inner.langs();
        if langs.is_empty() {
            return Err("This STT model declares no languages".into());
        }
        let req = requested.trim();
        if !req.is_empty() {
            if let Some(exact) = langs.iter().find(|l| l.eq_ignore_ascii_case(req)) {
                return Ok((*exact).to_string());
            }
            if let Some(base) = langs.iter().find(|l| l.split(['-', '_']).next().is_some_and(|b| b.eq_ignore_ascii_case(req))) {
                return Ok((*base).to_string());
            }
        }
        Ok(langs[0].to_string())
    }
}

/// A live streaming speech recognition session.
pub struct SttStream<'m> {
    session: tinyasr::Session<'m>,
    pub lang: String,
}

impl<'m> SttStream<'m> {
    /// Feed 16 kHz mono PCM samples in `[-1.0, 1.0]` and collect any partial or
    /// committed recognition events.
    pub fn push(&mut self, samples: &[f32]) -> Vec<Event> {
        map_events(self.session.push(samples))
    }

    /// Flush remaining buffered audio and finalize open words.
    pub fn finish(&mut self) -> Vec<Event> {
        map_events(self.session.finish())
    }
}

fn map_events(events: Vec<tinyasr::Event>) -> Vec<Event> {
    let mut out = Vec::new();
    for ev in events {
        match ev {
            tinyasr::Event::Commit(words) if !words.is_empty() => {
                out.push(Event::Commit(words.into_iter().map(Word::from).collect()));
            }
            tinyasr::Event::Replace(words) => {
                out.push(Event::Replace(words.into_iter().map(Word::from).collect()));
            }
            tinyasr::Event::Partial { open, tail } => {
                let mut all: Vec<Word> = open.into_iter().map(Word::from).collect();
                all.extend(tail.into_iter().map(Word::from));
                out.push(Event::Partial(join_words(&all)));
            }
            _ => {}
        }
    }
    out
}

/// Verify that a staged STT model directory loads cleanly into TinyASR before
/// installing it permanently.
pub fn verify_dir(dir: &Path) -> Result<(), String> {
    let model = SttModel::load_dir(dir)?;
    let langs = model.langs();
    if langs.is_empty() {
        return Err("STT model has no languages".into());
    }
    let _ = model.stream(&langs[0])?;
    Ok(())
}

/// Convert signed 16-bit little-endian PCM bytes into normalized `f32` samples.
pub fn pcm_s16le_to_f32(bytes: &[u8], out: &mut Vec<f32>) {
    out.clear();
    out.reserve(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        let s = i16::from_le_bytes([chunk[0], chunk[1]]);
        out.push(s as f32 / 32768.0);
    }
}

/// Compute root-mean-square loudness in `[0.0, 1.0]` for live audio meters.
pub fn rms_level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|s| s * s).sum();
    (sum / samples.len() as f32).sqrt().clamp(0.0, 1.0)
}

fn find_file(dir: &Path, exact: &[&str], suffixes: &[&str]) -> Option<PathBuf> {
    for name in exact {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    entries.sort();
    for p in entries {
        let lower = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
        if suffixes.iter().any(|s| lower.ends_with(s)) {
            return Some(p);
        }
    }
    None
}

fn maybe_unpack_gz(path: &Path, limit: usize) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let plain_name = name.strip_suffix(".gz")?;
    let plain_path = path.with_file_name(plain_name);
    if plain_path.is_file() {
        return Some(plain_path);
    }
    let data = read_maybe_gz(path, limit).ok()?;
    let tmp = path.with_file_name(format!(".{plain_name}.tmp.{}", std::process::id()));
    if std::fs::write(&tmp, &data).is_ok() && std::fs::rename(&tmp, &plain_path).is_ok() {
        return Some(plain_path);
    }
    let _ = std::fs::remove_file(&tmp);
    None
}

fn read_maybe_gz(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let raw = std::fs::read(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
    if raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b {
        sys::inflate::gunzip_limit(&raw, limit)
            .ok_or_else(|| format!("Could not decompress {}", path.display()))
    } else {
        Ok(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_words_respecting_join_flag() {
        let words = vec![
            Word { text: "Hello,".into(), start: 0.0, end: 0.4, join: false },
            Word { text: "world!".into(), start: 0.4, end: 0.8, join: false },
            Word { text: "你".into(), start: 1.0, end: 1.2, join: false },
            Word { text: "好".into(), start: 1.2, end: 1.4, join: true },
        ];
        assert_eq!(join_words(&words), "Hello, world! 你好");
    }

    #[test]
    fn converts_pcm_and_computes_rms() {
        let mut out = Vec::new();
        let bytes: Vec<u8> = [0i16, 16384, -16384, 0].into_iter().flat_map(i16::to_le_bytes).collect();
        pcm_s16le_to_f32(&bytes, &mut out);
        assert_eq!(out.len(), 4);
        assert!((out[1] - 0.5).abs() < 1e-4);
        assert!((rms_level(&out) - (0.5f32 / 4.0f32).sqrt()).abs() < 1e-3);
    }
}

#[cfg(test)]
#[test]
#[ignore = "set ZEPH_TEST_STT to a disposable copy of a TinyASR bundle"]
fn repeated_streams_release_model() {
    let dir = std::env::var_os("ZEPH_TEST_STT").expect("ZEPH_TEST_STT");
    let hub = crate::Hub::default();
    for _ in 0..3 {
        let model = hub.stt(Path::new(&dir)).unwrap();
        assert!(hub.bytes() > 0);
        let mut stream = model.stream("en").unwrap();
        for _ in 0..250 {
            let _ = stream.push(&[0.; 640]);
        }
        let _ = stream.finish();
        drop(stream);
        drop(model);
        assert!(hub.unload(crate::Kind::Stt));
        assert_eq!(hub.bytes(), 0);
    }
}
