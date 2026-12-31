//! Text-to-speech (TTS) voice verification and metadata handling for local
//! Piper VITS ONNX voice bundles.

use std::path::{Path, PathBuf};

/// Parsed metadata for a local Piper VITS ONNX voice.
#[derive(Clone, Debug)]
pub struct Voice {
    pub model_path: PathBuf,
    pub config_path: PathBuf,
    pub sample_rate: u32,
    pub language: String,
    pub bytes: usize,
}

impl Voice {
    /// Load and validate a Piper voice folder containing `voice.onnx` and `voice.onnx.json`.
    pub fn load_dir(dir: &Path) -> Result<Voice, String> {
        let model_path = find_with_ext(dir, "voice.onnx", ".onnx")
            .ok_or_else(|| format!("Missing TTS ONNX model (.onnx) in {}", dir.display()))?;
        let config_path = find_with_ext(dir, "voice.onnx.json", ".onnx.json")
            .ok_or_else(|| format!("Missing Piper voice config (.onnx.json) in {}", dir.display()))?;

        let meta = std::fs::metadata(&model_path).map_err(|e| format!("{}: {e}", model_path.display()))?;
        if meta.len() < 1024 {
            return Err("TTS ONNX model file is unexpectedly small".into());
        }
        // Quick structural check that the ONNX protobuf begins with a valid wire tag.
        let mut head = [0u8; 16];
        {
            use std::io::Read;
            let mut f = std::fs::File::open(&model_path).map_err(|e| format!("{}: {e}", model_path.display()))?;
            f.read_exact(&mut head).map_err(|e| format!("{}: {e}", model_path.display()))?;
        }
        // ONNX ModelProto starts with ir_version (field 1 varint = 0x08) or another valid protobuf field.
        if head[0] == b'<' || head[0] == b'{' || head.starts_with(b"version ") {
            return Err("Downloaded voice file is not a binary ONNX model".into());
        }

        let cfg = std::fs::read_to_string(&config_path).map_err(|e| format!("{}: {e}", config_path.display()))?;
        if !cfg.contains("\"phoneme_id_map\"") || !cfg.contains("\"audio\"") {
            return Err("Voice config is not a valid Piper VITS voice configuration".into());
        }

        let sample_rate = extract_u32(&cfg, "\"sample_rate\"").unwrap_or(22050);
        let language = extract_str(&cfg, "\"code\"").unwrap_or_else(|| "en".into());
        Ok(Voice {
            model_path,
            config_path,
            sample_rate,
            language,
            bytes: meta.len() as usize + cfg.len(),
        })
    }
}

/// Verify a staged TTS voice directory before permanently installing it.
pub fn verify_dir(dir: &Path) -> Result<(), String> {
    let _ = Voice::load_dir(dir)?;
    Ok(())
}

fn find_with_ext(dir: &Path, exact: &str, suffix: &str) -> Option<PathBuf> {
    let p = dir.join(exact);
    if p.is_file() {
        return Some(p);
    }
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    all.sort();
    all.into_iter().find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.to_ascii_lowercase().ends_with(suffix)))
}

fn extract_u32(json: &str, key: &str) -> Option<u32> {
    let rest = json.split_once(key)?.1.trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn extract_str(json: &str, key: &str) -> Option<String> {
    let rest = json.split_once(key)?.1.trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let val: String = rest.chars().take_while(|c| *c != '"').collect();
    (!val.is_empty()).then_some(val)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_piper_voice_bundle() {
        let dir = std::env::temp_dir().join(format!("zeph-tts-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut fake_onnx = vec![0x08u8, 0x07];
        fake_onnx.resize(2048, 0);
        std::fs::write(dir.join("voice.onnx"), &fake_onnx).unwrap();
        std::fs::write(
            dir.join("voice.onnx.json"),
            r#"{"audio":{"sample_rate":22050},"language":{"code":"en_US"},"phoneme_id_map":{"_":[0]}}"#,
        )
        .unwrap();
        let v = Voice::load_dir(&dir).unwrap();
        assert_eq!(v.sample_rate, 22050);
        assert_eq!(v.language, "en_US");
        assert!(verify_dir(&dir).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
