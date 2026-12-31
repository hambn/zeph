//! Multi-category, multi-registry model Marketplace backend.
//!
//! Browses, searches, inspects, and installs verified Zeph-compatible models
//! across OCR (PP-OCR / RapidOCR ONNX), STT (Telegram TinyASR INT4), and TTS
//! (Piper VITS ONNX) from Hugging Face, ModelScope, and GitHub.

use super::{BUILT_IN, MADE, MOST, Model, OCR, Part, STT, Shelf, TTS, read};
use crate::json::Json;
use crate::{dirs, net};
use std::fs;
use std::path::Path;

/// Category filter values in the Marketplace dropdown.
pub const KINDS: &[&str] = &["All", "OCR", "STT", "TTS"];

/// Registry filter values in the Marketplace dropdown.
pub const SOURCES: &[&str] = &[
    "All registries",
    "Hugging Face",
    "ModelScope",
    "GitHub",
];

/// An explicit pinned file to download for curated multi-model repositories
/// (such as `TelegramMessenger/TinyASR` or `rhasspy/piper-voices`).
#[derive(Clone, Debug, PartialEq)]
pub struct DirectFile {
    pub target: String,
    pub url: String,
    pub size: u64,
    pub digest: Option<String>,
}

/// A model entry displayed in the Marketplace grid and Detail sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Remote {
    /// Sanitized local folder id under `models/<kind>/`.
    pub id: String,
    /// Upstream repository identifier (e.g. `TelegramMessenger/TinyASR`).
    pub repo: String,
    /// Organization or creator name (e.g. `TelegramMessenger`, `PaddlePaddle`, `rhasspy`).
    pub author: String,
    pub name: String,
    /// Concise 1–2 line summary for marketplace cards.
    pub about: String,
    /// Detailed overview shown when the user opens the model's detail sheet.
    pub details: String,
    /// Registry name (`"Hugging Face"`, `"ModelScope"`, `"GitHub"`).
    pub source: &'static str,
    /// Model category (`"ocr"`, `"stt"`, `"tts"`).
    pub kind: String,
    /// Runtime / architecture label (e.g. `"TinyASR INT4"`, `"PP-OCRv5 ONNX"`, `"Piper VITS ONNX"`).
    pub runtime: String,
    /// License identifier (e.g. `"Apache-2.0"`, `"MIT"`).
    pub license: String,
    /// Human-readable languages / scripts covered by this model.
    pub languages: Vec<String>,
    /// Approximate download size in bytes (0 if resolved dynamically on download).
    pub size: u64,
    /// Direct web page URL (opens in browser from the detail view).
    pub url: String,
    pub downloads: u64,
    pub likes: u64,
    /// True for officially verified Zeph-compatible models.
    pub verified: bool,
    /// Explicit pinned file list for curated entries from monorepos.
    pub direct_files: Vec<DirectFile>,
}

impl Remote {
    /// Whether a model with this id is already downloaded locally.
    pub fn is_here(&self) -> bool {
        Shelf::new(&self.kind).has(&self.id)
    }

    /// Display label for this model's category (`"OCR"`, `"STT"`, `"TTS"`).
    pub fn kind_label(&self) -> &'static str {
        match self.kind.as_str() {
            STT => "STT",
            TTS => "TTS",
            _ => "OCR",
        }
    }

    /// Where in Zeph this model can be used.
    pub fn used_in(&self) -> &'static str {
        match self.kind.as_str() {
            STT => "Live Speech to text tool (microphone, per-app, system audio & direct typing)",
            TTS => "Local neural voice reading aloud in Translate, Dictionary, OCR and Speech to text",
            _ => "OCR tool (screen capture & crop), Files search (images, PDFs, videos, docs) and Clipboard",
        }
    }
}

/// Map UI category filter (`"All"`, `"OCR"`, `"STT"`, `"TTS"`) to internal kind key.
pub fn kind_filter_key(label: &str) -> Option<&'static str> {
    match label.to_ascii_lowercase().as_str() {
        "ocr" => Some(OCR),
        "stt" | "speech" | "speech to text" => Some(STT),
        "tts" | "voice" | "text to speech" => Some(TTS),
        _ => None,
    }
}

/// Sanitize a repository id into a safe folder name.
pub fn slug(repo: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for b in repo.bytes() {
        let c = b.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'.' {
            out.push(c as char);
            dash = false;
        } else if !out.is_empty() && !dash {
            out.push('-');
            dash = true;
        }
    }
    let trimmed = out.trim_matches(['-', '.']);
    if trimmed.is_empty() { "model".into() } else { trimmed.chars().take(72).collect() }
}

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

const TINYASR_COMMIT: &str = "0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239";
const TINYASR_VAD_SIZE: u64 = 1_936_861;
const TINYASR_VAD_SHA: &str = "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13";
const PIPER_COMMIT: &str = "8d2c956a41f53fda9e69322732b123196795ab29";

fn tinyasr_entry(
    file_stem: &str,
    name: &str,
    about: &str,
    langs: &[&str],
    size: u64,
    sha: &str,
    source: &'static str,
) -> Remote {
    let (repo, url, base_url) = if source == SOURCES[3] {
        (
            "dkaraush/tinyasr",
            "https://github.com/dkaraush/tinyasr",
            "https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/models",
        )
    } else {
        (
            "TelegramMessenger/TinyASR",
            "https://huggingface.co/TelegramMessenger/TinyASR",
            "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models",
        )
    };
    let id = format!("tinyasr-{file_stem}");
    Remote {
        id,
        repo: repo.into(),
        author: if source == SOURCES[3] { "dkaraush (Telegram)".into() } else { "TelegramMessenger".into() },
        name: name.into(),
        about: about.into(),
        details: format!(
            "Official Telegram TinyASR INT4 Zipformer/Zapformer streaming speech recognition model ({file_stem}.tzf.gz) paired with Silero VAD. Runs 100% locally on CPU with live streaming partials, automatic punctuation, capitalization, end-of-turn detection, and word-level timestamps in ~40 MB RAM."
        ),
        source,
        kind: STT.into(),
        runtime: "TinyASR INT4".into(),
        license: "Apache-2.0".into(),
        languages: langs.iter().map(|s| (*s).to_string()).collect(),
        size: size + TINYASR_VAD_SIZE,
        url: url.into(),
        downloads: 0,
        likes: 3433,
        verified: true,
        direct_files: vec![
            DirectFile {
                target: "model.tzf.gz".into(),
                url: format!("{base_url}/{file_stem}.tzf.gz"),
                size,
                digest: Some(sha.into()),
            },
            DirectFile {
                target: "silero_vad.onnx.gz".into(),
                url: format!("https://huggingface.co/TelegramMessenger/TinyASR/resolve/{TINYASR_COMMIT}/models/silero_vad.onnx.gz"),
                size: TINYASR_VAD_SIZE,
                digest: Some(TINYASR_VAD_SHA.into()),
            },
        ],
    }
}

fn piper_entry(
    id: &str,
    name: &str,
    about: &str,
    langs: &[&str],
    path: &str,
    stem: &str,
    onnx_size: u64,
    onnx_sha: &str,
    json_size: u64,
    json_sha: &str,
) -> Remote {
    Remote {
        id: id.into(),
        repo: "rhasspy/piper-voices".into(),
        author: "rhasspy".into(),
        name: name.into(),
        about: about.into(),
        details: format!(
            "Piper neural text-to-speech voice ({stem}) from Hugging Face rhasspy/piper-voices. Fast local 22 kHz VITS ONNX voice architecture built for natural offline speech synthesis on desktop CPU."
        ),
        source: SOURCES[1],
        kind: TTS.into(),
        runtime: "Piper VITS ONNX".into(),
        license: "MIT / CC-BY".into(),
        languages: langs.iter().map(|s| (*s).to_string()).collect(),
        size: onnx_size + json_size,
        url: format!("https://huggingface.co/rhasspy/piper-voices/tree/main/{path}"),
        downloads: 0,
        likes: 1200,
        verified: true,
        direct_files: vec![
            DirectFile {
                target: "voice.onnx".into(),
                url: format!("https://huggingface.co/rhasspy/piper-voices/resolve/{PIPER_COMMIT}/{path}/{stem}.onnx"),
                size: onnx_size,
                digest: Some(onnx_sha.into()),
            },
            DirectFile {
                target: "voice.onnx.json".into(),
                url: format!("https://huggingface.co/rhasspy/piper-voices/resolve/{PIPER_COMMIT}/{path}/{stem}.onnx.json"),
                size: json_size,
                digest: Some(json_sha.into()),
            },
        ],
    }
}

/// Curated verified Hugging Face Marketplace models across STT, OCR, and TTS.
pub fn curated_extra(kind_filter: &str) -> Vec<Remote> {
    let want = kind_filter_key(kind_filter);
    let mut out = Vec::new();

    // 1. Speech-to-Text (Telegram TinyASR packs on Hugging Face)
    if want.is_none() || want == Some(STT) {
        let stt_packs: &[(&str, &str, &str, &[&str], u64, &str)] = &[
            ("en-es-it-pt", "TinyASR · English, Spanish, Italian & Portuguese", "Multilingual Latin speech pack with punctuation & live streaming", &["English", "Spanish", "Italian", "Portuguese"], 32_201_841, "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20"),
            ("en-fa", "TinyASR · English & Persian", "Bilingual English and Persian (Farsi) live streaming speech pack", &["English", "Persian"], 30_111_631, "026ec5da9f9eede7619f2c18e1fe2766a389dd6368f998572d2edc7cb9e36411"),
            ("fa", "TinyASR · Persian (Dedicated)", "Dedicated Persian (Farsi) INT4 speech recognition model", &["Persian"], 35_815_690, "88dce8f9af55e337f325834222808017fe5764a35e5a8ac52375b4779808e71f"),
            ("ar", "TinyASR · Arabic", "Arabic MSA and regional dialects (Egyptian, Levantine, Gulf, Maghrebi)", &["Arabic"], 31_288_180, "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3"),
            ("en-ru-uk", "TinyASR · English, Russian & Ukrainian", "Trilingual English, Russian and Ukrainian streaming speech pack", &["English", "Russian", "Ukrainian"], 33_400_935, "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53"),
            ("fr-de", "TinyASR · French & German", "Bilingual French and German INT4 streaming speech model", &["French", "German"], 32_274_593, "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226"),
            ("zh", "TinyASR · Chinese (Mandarin)", "Mandarin Chinese streaming speech recognition with punctuation", &["Chinese"], 37_248_428, "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59"),
            ("ja", "TinyASR · Japanese", "Japanese INT4 streaming speech recognition pack", &["Japanese"], 38_764_152, "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7"),
            ("ko", "TinyASR · Korean", "Korean INT4 streaming speech recognition pack", &["Korean"], 37_771_646, "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0"),
            ("tr-az", "TinyASR · Turkish & Azerbaijani", "Turkish and Azerbaijani streaming speech pack", &["Turkish", "Azerbaijani"], 31_313_496, "8c24de3262e4615cb0734a32be7ebf9e48eaddf60d9a9bfd4f95d16bb0691a78"),
            ("hi-mr-ur", "TinyASR · Hindi, Marathi & Urdu", "South Asian streaming speech pack for Hindi, Marathi and Urdu", &["Hindi", "Marathi", "Urdu"], 31_845_582, "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed"),
            ("pl-cs-sk", "TinyASR · Polish, Czech & Slovak", "West Slavic streaming speech pack", &["Polish", "Czech", "Slovak"], 31_813_763, "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd"),
            ("nl-sv-no-da-is-af", "TinyASR · Dutch & Nordic", "Dutch, Swedish, Norwegian, Danish, Icelandic and Afrikaans", &["Dutch", "Swedish", "Norwegian", "Danish", "Icelandic", "Afrikaans"], 38_278_216, "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234"),
            ("he", "TinyASR · Hebrew", "Hebrew INT4 streaming speech recognition pack", &["Hebrew"], 37_799_563, "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365"),
            ("el", "TinyASR · Greek", "Greek INT4 streaming speech recognition pack", &["Greek"], 35_845_004, "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361"),
            ("vi", "TinyASR · Vietnamese", "Vietnamese INT4 streaming speech recognition pack", &["Vietnamese"], 36_794_068, "57435cb0ccc03aabd571b15fe550dcb5474f7abc75d4e7f541aaa7d5cf6d25fe"),
            ("id-ms", "TinyASR · Indonesian & Malay", "Indonesian and Malay streaming speech pack", &["Indonesian", "Malay"], 31_307_736, "5f4dc3a9a59b4ffbac3dfcef3cbd487c1859cb3967f38c1400e7a85230ae7eac"),
            ("bg-sr-hr-bs-sl-mk", "TinyASR · South Slavic", "Bulgarian, Serbian, Croatian, Bosnian, Slovenian and Macedonian", &["Bulgarian", "Serbian", "Croatian", "Bosnian", "Slovenian", "Macedonian"], 36_792_910, "5a0818f88129b4ca15a6e5684901329a056661d9b8b8025d69ac8bb242d9d189"),
            ("hu-fi-et", "TinyASR · Hungarian, Finnish & Estonian", "Uralic streaming speech pack", &["Hungarian", "Finnish", "Estonian"], 37_774_766, "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353"),
            ("th-lo", "TinyASR · Thai & Lao", "Thai and Lao streaming speech pack", &["Thai", "Lao"], 36_804_870, "0293cfe94a3a344c308365e348570427d6436f7bcc737da961d69eedc4c2b7d8"),
            ("ku", "TinyASR · Kurdish", "Kurdish INT4 streaming speech recognition pack", &["Kurdish"], 36_787_158, "142e1985f19571e75761fecd7d40d27d67f6c21090e4245cdebbb28205b08ae8"),
            ("yue", "TinyASR · Cantonese", "Cantonese INT4 streaming speech recognition pack", &["Cantonese"], 39_728_127, "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e"),
        ];
        for (stem, name, about, langs, size, sha) in stt_packs {
            out.push(tinyasr_entry(stem, name, about, langs, *size, sha, SOURCES[1]));
        }
    }

    // 2. OCR (Verified Hugging Face PP-OCRv5/v6 ONNX models)
    if want.is_none() || want == Some(OCR) {
        let ocr_items: &[(&str, &str, &str, &[&str], u64)] = &[
            ("PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx", "Latin (PP-OCRv5)", "European Latin scripts with diacritics (French, German, Spanish, Polish, Czech, Vietnamese)", &["French", "German", "Spanish", "Polish", "Czech", "Vietnamese"], 9_800_000),
            ("PaddlePaddle/eslav_PP-OCRv5_mobile_rec_onnx", "East Slavic (PP-OCRv5)", "Russian, Ukrainian and Belarusian text recognition model", &["Russian", "Ukrainian", "Belarusian"], 9_800_000),
            ("PaddlePaddle/en_PP-OCRv5_mobile_rec_onnx", "English (PP-OCRv5)", "Dedicated English text recognition model optimized for screenshots & docs", &["English"], 9_600_000),
            ("PaddlePaddle/arabic_PP-OCRv5_mobile_rec_onnx", "Arabic & Persian (PP-OCRv5)", "Arabic, Persian (Farsi), Urdu and Kurdish script recognition", &["Arabic", "Persian", "Urdu"], 9_800_000),
            ("PaddlePaddle/korean_PP-OCRv5_mobile_rec_onnx", "Korean (PP-OCRv5)", "Korean Hangul and English text recognition model", &["Korean", "English"], 15_200_000),
            ("PaddlePaddle/devanagari_PP-OCRv5_mobile_rec_onnx", "Devanagari (PP-OCRv5)", "Hindi, Marathi, Nepali and Sanskrit recognition model", &["Hindi", "Marathi", "Nepali"], 9_700_000),
            ("PaddlePaddle/th_PP-OCRv5_mobile_rec_onnx", "Thai (PP-OCRv5)", "Thai script text recognition model", &["Thai"], 9_700_000),
            ("PaddlePaddle/el_PP-OCRv5_mobile_rec_onnx", "Greek (PP-OCRv5)", "Greek script text recognition model", &["Greek"], 9_600_000),
            ("PaddlePaddle/PP-OCRv5_mobile_rec_onnx", "Multilingual Mobile (PP-OCRv5)", "Fast Chinese, English and Japanese mobile recognition model", &["Chinese", "English", "Japanese"], 16_500_000),
            ("PaddlePaddle/PP-OCRv5_server_rec_onnx", "Multilingual Server (PP-OCRv5)", "High-accuracy Chinese, English and Japanese server recognition model", &["Chinese", "English", "Japanese"], 84_000_000),
        ];
        for (repo, name, about, langs, size) in ocr_items {
            out.push(Remote {
                id: slug(repo),
                repo: (*repo).into(),
                author: "PaddlePaddle".into(),
                name: (*name).into(),
                about: (*about).into(),
                details: format!(
                    "Verified PaddleOCR v5 ONNX recognition network hosted on Hugging Face ({repo}). Automatically paired with Zeph's shared PP-OCRv6 text detector and verified by running a live probe tensor before installation."
                ),
                source: SOURCES[1],
                kind: OCR.into(),
                runtime: "PP-OCRv5 ONNX".into(),
                license: "Apache-2.0".into(),
                languages: langs.iter().map(|s| (*s).to_string()).collect(),
                size: *size,
                url: format!("https://huggingface.co/{repo}"),
                downloads: 0,
                likes: 0,
                verified: true,
                direct_files: Vec::new(),
            });
        }
    }

    // 3. Text-to-Speech (Verified Hugging Face Piper VITS ONNX voices)
    if want.is_none() || want == Some(TTS) {
        out.extend([
            piper_entry("piper-en-us-lessac", "Piper · English US (Lessac)", "Clear, natural American English 22 kHz neural voice", &["English (US)"], "en/en_US/lessac/medium", "en_US-lessac-medium", 63_201_294, "5efe09e69902187827af646e1a6e9d269dee769f9877d17b16b1b46eeaaf019f", 4_885, "efe19c417bed055f2d69908248c6ba650fa135bc868b0e6abb3da181dab690a0"),
            piper_entry("piper-en-us-amy", "Piper · English US (Amy · Fast)", "Lightweight American English 16 kHz voice for instant synthesis", &["English (US)"], "en/en_US/amy/low", "en_US-amy-low", 63_104_526, "a5a91abb7de0f104358a25aded480ddacf1ff0762886325886ec406a2e86aab3", 4_164, "2250a9a605b8dc35a116717fadc5056695dd809e34a15d02f72a0f52d53d3ebb"),
            piper_entry("piper-en-gb-alan", "Piper · English UK (Alan)", "British English 22 kHz neural voice", &["English (UK)"], "en/en_GB/alan/medium", "en_GB-alan-medium", 63_221_984, "149984ff0aedb53d9d5a0051f5ce5d0532bca5237d7a8f16ec624d4d98904dd1", 6_251, "7031e69a78c5341023de991664157704abc5c2e1e8068cdf0e91c7338fcfe685"),
            piper_entry("piper-fa-ir-amir", "Piper · Persian (Amir)", "Persian (Farsi) 22 kHz neural voice", &["Persian"], "fa/fa_IR/amir/medium", "fa_IR-amir-medium", 63_221_984, "e8c2f4c8381bec787bec81cedf6d0b32ddeb5eaeb136cc1c554014614eefe443", 6_067, "fd8f253ea8b1233416d13fecc224ac72aede19e6eaf10a8ec9002dae46969130"),
            piper_entry("piper-ar-jo-kareem", "Piper · Arabic (Kareem)", "Arabic 22 kHz neural voice", &["Arabic"], "ar/ar_JO/kareem/medium", "ar_JO-kareem-medium", 63_221_984, "4b8adef5312e5fce20abb2b10a2426f423b83a662e1dbb32aa12127a4af38bca", 6_084, "09f4f2134f392f7bd006708252bead7e0b836c51d368df0133dbd0f8efce3f22"),
            piper_entry("piper-de-de-thorsten", "Piper · German (Thorsten)", "German 22 kHz neural voice", &["German"], "de/de_DE/thorsten/medium", "de_DE-thorsten-medium", 63_221_984, "fd270eb3d1ebf91d763f8a0f949b1b1bebdfefaea18c3aaf8577dd34536e064f", 6_455, "e5bb7410dcbbcc0be6f4544f6bc66612b315ab5cb3099ec44bb46d860bc7cca9"),
            piper_entry("piper-fr-fr-siwis", "Piper · French (Siwis)", "French 22 kHz neural voice", &["French"], "fr/fr_FR/siwis/medium", "fr_FR-siwis-medium", 63_221_984, "b1d946fd68d0347155fa59bce0a018924abbef3c1561181db45ca463d83963ef", 6_369, "3b3efdbcdcae930c40d8255527170ec5c87bf05e510b67f53d75fd028df40f43"),
            piper_entry("piper-es-es-davefx", "Piper · Spanish (DaveFX)", "Spanish 22 kHz neural voice", &["Spanish"], "es/es_ES/davefx/medium", "es_ES-davefx-medium", 63_221_984, "d2c9224e122321aac3c33343957fff4d0f465226cb74c66b0f520ca3f8c0dd07", 6_175, "7d82d069eccca0f87963bd23c33166fe1ef6d24a6b231543931bfe692397f256"),
            piper_entry("piper-ru-ru-irina", "Piper · Russian (Irina)", "Russian 22 kHz neural voice", &["Russian"], "ru/ru_RU/irina/medium", "ru_RU-irina-medium", 63_221_984, "4b728cb782e535c3042df35a7f29c08a720e72ceb3ad681d5bc786db4011fadd", 6_142, "f525573fbc96f2f8c07cb4a1299496bd1aee3b807c81a27f408a6a282310491f"),
        ]);
    }

    out
}

/// Search online registries (Hugging Face, ModelScope, GitHub) across one or all
/// model categories, strictly filtering to Zeph-compatible architectures.
pub fn search(kind_filter: &str, source_filter: &str, query: &str) -> Result<Vec<Remote>, String> {
    let want_kind = kind_filter_key(kind_filter);
    let q = query.trim();
    let all_sources = source_filter.is_empty() || source_filter == SOURCES[0];
    let want_hf = all_sources || source_filter == SOURCES[1];
    let want_ms = all_sources || source_filter == SOURCES[2];
    let want_gh = all_sources || source_filter == SOURCES[3];

    let mut results = Vec::new();
    let mut errors = Vec::new();
    let mut any_ok = false;

    // 1. Hugging Face live API queries (OCR, STT, TTS)
    if want_hf {
        if want_kind.is_none() || want_kind == Some(OCR) {
            match search_hf_ocr(q) {
                Ok(v) => {
                    any_ok = true;
                    results.extend(v);
                }
                Err(e) => errors.push(e),
            }
        }
        if want_kind.is_none() || want_kind == Some(STT) {
            match search_hf_stt(q) {
                Ok(v) => {
                    any_ok = true;
                    results.extend(v);
                }
                Err(e) => errors.push(e),
            }
        }
        if want_kind.is_none() || want_kind == Some(TTS) {
            match search_hf_tts(q) {
                Ok(v) => {
                    any_ok = true;
                    results.extend(v);
                }
                Err(e) => errors.push(e),
            }
        }
    }

    // 2. ModelScope live API (OCR)
    if want_ms && (want_kind.is_none() || want_kind == Some(OCR)) {
        match search_modelscope(q) {
            Ok(v) => {
                any_ok = true;
                results.extend(v);
            }
            Err(e) => errors.push(e),
        }
    }

    // 3. GitHub TinyASR mirror (STT)
    if want_gh && (want_kind.is_none() || want_kind == Some(STT)) {
        any_ok = true;
        let ql = q.to_lowercase();
        for mut c in curated_extra(STT) {
            let hay = format!("{} {} {} {}", c.name, c.about, c.languages.join(" "), c.repo).to_lowercase();
            if ql.is_empty() || ql.split_whitespace().all(|w| hay.contains(w)) {
                c.source = SOURCES[3];
                c.repo = "dkaraush/tinyasr".into();
                c.author = "dkaraush (Telegram)".into();
                c.url = "https://github.com/dkaraush/tinyasr".into();
                results.push(c);
            }
        }
    }

    // Always merge matching curated verified Hugging Face models so multi-pack repos
    // (like TelegramMessenger/TinyASR and rhasspy/piper-voices) are cleanly browsable.
    if want_hf {
        let ql = q.to_lowercase();
        for c in curated_extra(kind_filter) {
            let hay = format!("{} {} {} {} {} {}", c.name, c.about, c.repo, c.runtime, c.kind, c.languages.join(" ")).to_lowercase();
            if ql.is_empty() || ql.split_whitespace().all(|w| hay.contains(w)) {
                if !results.iter().any(|r| r.id == c.id) {
                    results.push(c);
                }
            }
        }
    }

    if !any_ok && results.is_empty() {
        return Err(errors.into_iter().next().unwrap_or_else(|| "No registries could be reached".into()));
    }

    // Deduplicate by (kind, id) and sort verified & popular first.
    let mut dedup: Vec<Remote> = Vec::with_capacity(results.len());
    for r in results {
        if !dedup.iter().any(|d| d.kind == r.kind && d.id == r.id) {
            dedup.push(r);
        }
    }
    dedup.sort_by(|a, b| {
        b.verified
            .cmp(&a.verified)
            .then_with(|| b.downloads.cmp(&a.downloads))
            .then_with(|| b.likes.cmp(&a.likes))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(dedup)
}

/// Whether a repository name looks like a Zeph-compatible PP-OCR / RapidOCR
/// recognition ONNX model (rejecting detectors, classifiers, VLMs, TrOCR, etc.).
fn is_compatible_ocr_repo(lower: &str) -> bool {
    let family = lower.contains("pp-ocr")
        || lower.contains("ppocr")
        || lower.contains("paddleocr")
        || lower.contains("rapidocr");
    let excluded = [
        "_det", "-det", "/det", "_cls", "-cls", "layout", "table", "formula", "seal", "doc_ori", "unwarp",
        "trocr", "donut", "florence", "qwen", "deepseek", "got-ocr", "surya", "nougat", "easyocr", "doctr",
        "texify", "pix2tex", "vl", "vlm", "llm",
    ];
    family && !excluded.iter().any(|bad| lower.contains(bad))
}

fn search_hf_ocr(query: &str) -> Result<Vec<Remote>, String> {
    let term = if query.is_empty() {
        "PP-OCR onnx".to_string()
    } else if query.to_lowercase().contains("ocr") {
        format!("{query} onnx")
    } else {
        format!("PP-OCR {query} onnx")
    };
    let url = format!("https://huggingface.co/api/models?search={}&limit=35&sort=downloads&direction=-1", encode(&term));
    let body = net::fetch(&url)?;
    Ok(parse_hf_ocr(&body))
}

fn search_hf_stt(query: &str) -> Result<Vec<Remote>, String> {
    let term = if query.is_empty() { "tinyasr".to_string() } else { format!("tinyasr {query}") };
    let url = format!("https://huggingface.co/api/models?search={}&limit=20&sort=likes&direction=-1", encode(&term));
    let body = net::fetch(&url)?;
    Ok(parse_hf_stt(&body))
}

fn search_hf_tts(query: &str) -> Result<Vec<Remote>, String> {
    let term = if query.is_empty() { "piper-voices".to_string() } else { format!("piper {query} onnx") };
    let url = format!("https://huggingface.co/api/models?search={}&limit=20&sort=downloads&direction=-1", encode(&term));
    let body = net::fetch(&url)?;
    Ok(parse_hf_tts(&body))
}

fn search_modelscope(query: &str) -> Result<Vec<Remote>, String> {
    let term = if query.is_empty() { "PP-OCR".to_string() } else { format!("PP-OCR {query}") };
    let url = format!("https://www.modelscope.cn/api/v1/models?Name={}&PageSize=20", encode(&term));
    let body = net::fetch(&url)?;
    Ok(parse_modelscope(&body))
}

fn nice_name(repo: &str) -> String {
    let raw = repo.rsplit('/').next().unwrap_or(repo);
    raw.replace("_onnx", "")
        .replace("-onnx", "")
        .replace("_rec", "")
        .replace('_', " ")
        .trim()
        .to_string()
}

pub(crate) fn parse_hf_ocr(body: &str) -> Vec<Remote> {
    let Some(Json::List(items)) = Json::read(body) else { return Vec::new() };
    let mut out = Vec::new();
    for item in items {
        let repo = item.get("id").str();
        if repo.is_empty() {
            continue;
        }
        let lower = repo.to_lowercase();
        let tags: Vec<&str> = item.get("tags").list().iter().map(|t| t.str()).collect();
        let has_onnx = lower.contains("onnx") || tags.iter().any(|t| t.eq_ignore_ascii_case("onnx"));
        if !has_onnx || !is_compatible_ocr_repo(&lower) {
            continue;
        }
        let is_paddle = lower.starts_with("paddlepaddle/");
        let author = repo.split('/').next().unwrap_or("Hugging Face").to_string();
        let downloads = item.get("downloads").num().unwrap_or(0.0).max(0.0) as u64;
        let likes = item.get("likes").num().unwrap_or(0.0).max(0.0) as u64;
        let license = tags
            .iter()
            .find_map(|t| t.strip_prefix("license:"))
            .unwrap_or("Apache-2.0")
            .to_uppercase();
        let about = if downloads > 0 {
            format!("{} downloads · Compatible PP-OCR ONNX recognition model", count(downloads))
        } else {
            "Compatible PP-OCR ONNX recognition model on Hugging Face".into()
        };
        out.push(Remote {
            id: slug(repo),
            repo: repo.to_string(),
            author,
            name: nice_name(repo),
            about,
            details: format!("Community/official PP-OCR ONNX repository `{repo}` on Hugging Face. Downloaded files are automatically verified against Zeph's built-in ONNX runtime before installation."),
            source: SOURCES[1],
            kind: OCR.into(),
            runtime: "PP-OCR ONNX".into(),
            license,
            languages: Vec::new(),
            size: 0,
            url: format!("https://huggingface.co/{repo}"),
            downloads,
            likes,
            verified: is_paddle,
            direct_files: Vec::new(),
        });
    }
    out
}

pub(crate) fn parse_hf_stt(body: &str) -> Vec<Remote> {
    let Some(Json::List(items)) = Json::read(body) else { return Vec::new() };
    let mut out = Vec::new();
    for item in items {
        let repo = item.get("id").str();
        if repo.is_empty() {
            continue;
        }
        let lower = repo.to_lowercase();
        // Exclude the multi-pack official monorepo here since its individual packs are already curated.
        if lower == "telegrammessenger/tinyasr" {
            continue;
        }
        if !lower.contains("tinyasr") || lower.contains("onnx") || lower.contains("gguf") || lower.contains("litert") {
            continue;
        }
        let author = repo.split('/').next().unwrap_or("Hugging Face").to_string();
        let downloads = item.get("downloads").num().unwrap_or(0.0).max(0.0) as u64;
        let likes = item.get("likes").num().unwrap_or(0.0).max(0.0) as u64;
        out.push(Remote {
            id: slug(repo),
            repo: repo.to_string(),
            author,
            name: nice_name(repo),
            about: format!("TinyASR INT4 speech model · {} likes", count(likes)),
            details: format!("TinyASR-compatible `.tzf`/`.tzf.gz` model hosted on Hugging Face (`{repo}`). Verified with Zeph's built-in TinyASR runtime before installing."),
            source: SOURCES[1],
            kind: STT.into(),
            runtime: "TinyASR INT4".into(),
            license: "Apache-2.0".into(),
            languages: Vec::new(),
            size: 0,
            url: format!("https://huggingface.co/{repo}"),
            downloads,
            likes,
            verified: false,
            direct_files: Vec::new(),
        });
    }
    out
}

pub(crate) fn parse_hf_tts(body: &str) -> Vec<Remote> {
    let Some(Json::List(items)) = Json::read(body) else { return Vec::new() };
    let mut out = Vec::new();
    for item in items {
        let repo = item.get("id").str();
        if repo.is_empty() {
            continue;
        }
        let lower = repo.to_lowercase();
        if lower == "rhasspy/piper-voices" {
            continue;
        }
        if !lower.contains("piper") {
            continue;
        }
        let tags: Vec<&str> = item.get("tags").list().iter().map(|t| t.str()).collect();
        let has_onnx = lower.contains("onnx") || tags.iter().any(|t| t.eq_ignore_ascii_case("onnx"));
        if !has_onnx && !lower.contains("voice") {
            continue;
        }
        let author = repo.split('/').next().unwrap_or("Hugging Face").to_string();
        let downloads = item.get("downloads").num().unwrap_or(0.0).max(0.0) as u64;
        let likes = item.get("likes").num().unwrap_or(0.0).max(0.0) as u64;
        out.push(Remote {
            id: slug(repo),
            repo: repo.to_string(),
            author,
            name: nice_name(repo),
            about: format!("Piper VITS ONNX voice · {} downloads", count(downloads)),
            details: format!("Community Piper VITS ONNX voice repository `{repo}` on Hugging Face. Verified for a valid `.onnx` model and `.onnx.json` voice configuration before installing."),
            source: SOURCES[1],
            kind: TTS.into(),
            runtime: "Piper VITS ONNX".into(),
            license: "MIT".into(),
            languages: Vec::new(),
            size: 0,
            url: format!("https://huggingface.co/{repo}"),
            downloads,
            likes,
            verified: false,
            direct_files: Vec::new(),
        });
    }
    out
}

pub(crate) fn parse_modelscope(body: &str) -> Vec<Remote> {
    let Some(j) = Json::read(body) else { return Vec::new() };
    let data = j.get("Data");
    let list = if !data.get("Model").get("Models").list().is_empty() {
        data.get("Model").get("Models").list()
    } else {
        data.get("Models").list()
    };
    let mut out = Vec::new();
    for item in list {
        let path = item.get("Path").str();
        let name = item.get("Name").str();
        if path.is_empty() || name.is_empty() {
            continue;
        }
        let repo = format!("{path}/{name}");
        let lower = repo.to_lowercase();
        if !is_compatible_ocr_repo(&lower) {
            continue;
        }
        let downloads = item.get("Downloads").num().unwrap_or(0.0).max(0.0) as u64;
        let likes = item.get("Stars").num().unwrap_or(0.0).max(0.0) as u64;
        let desc = item.get("ChineseName").str();
        let about = if !desc.is_empty() { desc.to_string() } else { format!("ModelScope PP-OCR ONNX model ({repo})") };
        out.push(Remote {
            id: slug(&format!("ms-{repo}")),
            repo: repo.clone(),
            author: path.to_string(),
            name: nice_name(name),
            about,
            details: format!("PP-OCR ONNX model hosted on ModelScope (`{repo}`). Verified against Zeph's OCR engine before installation."),
            source: SOURCES[2],
            kind: OCR.into(),
            runtime: "PP-OCR ONNX".into(),
            license: "Apache-2.0".into(),
            languages: Vec::new(),
            size: 0,
            url: format!("https://www.modelscope.cn/models/{repo}"),
            downloads,
            likes,
            verified: false,
            direct_files: Vec::new(),
        });
    }
    out
}

pub fn count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

struct RemoteFile {
    target: String,
    url: String,
    size: u64,
    digest: Option<String>,
    plain_dict: bool,
}

/// Download a remote marketplace model into `models/<kind>/<id>`, running
/// `verify` on the staged directory before installing so incompatible models
/// are never kept.
pub fn download(remote: &Remote, tell: &mut dyn FnMut(u64) -> bool, verify: &dyn Fn(&Path) -> Result<(), String>) -> Result<Model, String> {
    let files: Vec<RemoteFile> = if !remote.direct_files.is_empty() {
        remote
            .direct_files
            .iter()
            .map(|f| RemoteFile {
                target: f.target.clone(),
                url: f.url.clone(),
                size: f.size,
                digest: f.digest.clone(),
                plain_dict: false,
            })
            .collect()
    } else {
        match remote.kind.as_str() {
            OCR => {
                if remote.source == SOURCES[2] {
                    resolve_modelscope_ocr(&remote.repo)?
                } else {
                    resolve_hf_ocr(&remote.repo)?
                }
            }
            STT => resolve_hf_stt(&remote.repo)?,
            TTS => resolve_hf_tts(&remote.repo)?,
            _ => return Err("Unsupported model category".into()),
        }
    };

    crate::folders::made(crate::folders::MODELS);
    let shelf = Shelf::new(&remote.kind);
    let not = |e: std::io::Error| format!("It could not be kept: {e}");
    dirs::private(&shelf.dir).map_err(not)?;

    let part = shelf.dir.join(format!(".{}-{}", remote.id, std::process::id()));
    let _ = fs::remove_dir_all(&part);
    dirs::private(&part).map_err(not)?;

    let res: Result<(), String> = (|| {
        let mut done = 0u64;
        for f in &files {
            let to = part.join(&f.target);
            let copied = f.digest.as_ref().is_some_and(|d| {
                let p = Part { name: f.target.clone(), url: f.url.clone(), size: f.size, digest: d.clone() };
                shelf.alike(&p, &to)
            });
            if !copied {
                let cap = if f.size > 0 { f.size.min(MOST) } else { MOST };
                net::save(&f.url, &to, cap, &mut |n| tell(done + n))?;
                if let Some(expected) = &f.digest {
                    if super::digest(&to).map_err(not)? != *expected {
                        return Err("What came is not what was published, so it was thrown away".into());
                    }
                }
            }
            if f.plain_dict {
                let raw = fs::read_to_string(&to).map_err(not)?;
                if !raw.contains("character_dict:") {
                    let yml = dict_txt_to_yml(&raw);
                    fs::write(&to, yml).map_err(not)?;
                }
            }
            let actual = fs::metadata(&to).map_or(f.size, |m| m.len());
            done += actual;
        }
        verify(&part).map_err(|e| format!("Not compatible with Zeph's {} runtime ({e})", remote.kind_label()))?;
        write_meta(&part, remote).map_err(not)?;
        let mut made = String::new();
        for f in &files {
            if let Ok(d) = super::digest(&part.join(&f.target)) {
                made.push_str(&d);
                made.push('\n');
            }
        }
        fs::write(part.join(MADE), made).map_err(not)?;

        let dest = shelf.dir.join(&remote.id);
        if dest.exists() {
            fs::remove_dir_all(&dest).map_err(not)?;
        }
        fs::rename(&part, &dest).map_err(not)?;
        Ok(())
    })();

    let _ = fs::remove_dir_all(&part);
    res?;

    Ok(Model {
        kind: remote.kind.clone(),
        id: remote.id.clone(),
        name: remote.name.clone(),
        about: remote.about.clone(),
        source: remote.source.into(),
        base: remote.kind != OCR,
        recommended: false,
        languages: remote.languages.clone(),
        parts: Vec::new(),
    })
}

fn default_detector() -> Option<RemoteFile> {
    let quick = read(BUILT_IN, OCR).into_iter().find(|m| m.id == "quick")?;
    let find = quick.parts.into_iter().find(|p| p.name == "find.onnx")?;
    Some(RemoteFile {
        target: "find.onnx".into(),
        url: find.url,
        size: find.size,
        digest: Some(find.digest),
        plain_dict: false,
    })
}

fn default_vad() -> RemoteFile {
    RemoteFile {
        target: "silero_vad.onnx.gz".into(),
        url: format!("https://huggingface.co/TelegramMessenger/TinyASR/resolve/{TINYASR_COMMIT}/models/silero_vad.onnx.gz"),
        size: TINYASR_VAD_SIZE,
        digest: Some(TINYASR_VAD_SHA.into()),
        plain_dict: false,
    }
}

fn resolve_hf_ocr(repo: &str) -> Result<Vec<RemoteFile>, String> {
    let mut entries = fetch_hf_tree(repo, false)?;
    if !entries.iter().any(|(p, _)| p.to_ascii_lowercase().ends_with(".onnx")) {
        entries = fetch_hf_tree(repo, true)?;
    }
    pick_ocr_files(&entries, |path| format!("https://huggingface.co/{repo}/resolve/main/{path}"))
}

fn resolve_hf_stt(repo: &str) -> Result<Vec<RemoteFile>, String> {
    let mut entries = fetch_hf_tree(repo, false)?;
    if !entries.iter().any(|(p, _)| {
        let l = p.to_ascii_lowercase();
        l.ends_with(".tzf") || l.ends_with(".tzf.gz")
    }) {
        entries = fetch_hf_tree(repo, true)?;
    }
    let asr = entries
        .iter()
        .find(|(p, _)| {
            let l = p.to_ascii_lowercase();
            l.ends_with(".tzf.gz") || l.ends_with(".tzf")
        })
        .ok_or_else(|| "This repository does not contain a TinyASR (.tzf / .tzf.gz) model".to_string())?;
    let target = if asr.0.to_ascii_lowercase().ends_with(".gz") { "model.tzf.gz" } else { "model.tzf" };
    let mut out = vec![RemoteFile {
        target: target.into(),
        url: format!("https://huggingface.co/{repo}/resolve/main/{}", asr.0),
        size: asr.1,
        digest: None,
        plain_dict: false,
    }];
    if let Some((vad_p, vad_s)) = entries.iter().find(|(p, _)| {
        let l = p.to_ascii_lowercase();
        l.contains("vad") && (l.ends_with(".onnx") || l.ends_with(".onnx.gz"))
    }) {
        let vt = if vad_p.to_ascii_lowercase().ends_with(".gz") { "silero_vad.onnx.gz" } else { "silero_vad.onnx" };
        out.push(RemoteFile {
            target: vt.into(),
            url: format!("https://huggingface.co/{repo}/resolve/main/{vad_p}"),
            size: *vad_s,
            digest: None,
            plain_dict: false,
        });
    } else {
        out.push(default_vad());
    }
    Ok(out)
}

fn resolve_hf_tts(repo: &str) -> Result<Vec<RemoteFile>, String> {
    let mut entries = fetch_hf_tree(repo, false)?;
    if !entries.iter().any(|(p, _)| p.to_ascii_lowercase().ends_with(".onnx")) {
        entries = fetch_hf_tree(repo, true)?;
    }
    let onnx = entries
        .iter()
        .find(|(p, _)| p.to_ascii_lowercase().ends_with(".onnx"))
        .ok_or_else(|| "This repository does not contain a Piper ONNX voice model".to_string())?;
    let cfg_name = format!("{}.json", onnx.0);
    let cfg = entries
        .iter()
        .find(|(p, _)| p == &cfg_name)
        .or_else(|| entries.iter().find(|(p, _)| p.to_ascii_lowercase().ends_with(".onnx.json")))
        .ok_or_else(|| "This repository does not contain a Piper .onnx.json voice config".to_string())?;
    Ok(vec![
        RemoteFile {
            target: "voice.onnx".into(),
            url: format!("https://huggingface.co/{repo}/resolve/main/{}", onnx.0),
            size: onnx.1,
            digest: None,
            plain_dict: false,
        },
        RemoteFile {
            target: "voice.onnx.json".into(),
            url: format!("https://huggingface.co/{repo}/resolve/main/{}", cfg.0),
            size: cfg.1,
            digest: None,
            plain_dict: false,
        },
    ])
}

fn fetch_hf_tree(repo: &str, recursive: bool) -> Result<Vec<(String, u64)>, String> {
    let suffix = if recursive { "?recursive=true" } else { "" };
    let url = format!("https://huggingface.co/api/models/{repo}/tree/main{suffix}");
    let body = net::fetch(&url)?;
    let Some(Json::List(items)) = Json::read(&body) else {
        return Err("Could not read the repository file list".into());
    };
    let mut out = Vec::new();
    for item in items {
        if item.get("type").str() != "file" {
            continue;
        }
        let path = item.get("path").str();
        if path.is_empty() {
            continue;
        }
        let size = item.get("lfs").get("size").num().or_else(|| item.get("size").num()).unwrap_or(0.0).max(0.0) as u64;
        out.push((path.to_string(), size));
    }
    Ok(out)
}

fn resolve_modelscope_ocr(repo: &str) -> Result<Vec<RemoteFile>, String> {
    let url = format!("https://www.modelscope.cn/api/v1/models/{repo}/repo/files?Revision=master");
    let body = net::fetch(&url)?;
    let Some(j) = Json::read(&body) else {
        return Err("Could not read the ModelScope file list".into());
    };
    let files = j.get("Data").get("Files").list();
    let entries: Vec<(String, u64)> = files
        .iter()
        .filter(|f| f.get("Type").str() == "blob")
        .filter_map(|f| {
            let p = f.get("Path").str();
            (!p.is_empty()).then(|| (p.to_string(), f.get("Size").num().unwrap_or(0.0).max(0.0) as u64))
        })
        .collect();
    pick_ocr_files(&entries, |path| format!("https://www.modelscope.cn/models/{repo}/resolve/master/{path}"))
}

fn pick_ocr_files(entries: &[(String, u64)], url_of: impl Fn(&str) -> String) -> Result<Vec<RemoteFile>, String> {
    let onnx: Vec<&(String, u64)> = entries.iter().filter(|(p, _)| p.to_ascii_lowercase().ends_with(".onnx")).collect();
    let rec = onnx
        .iter()
        .find(|(p, _)| p.eq_ignore_ascii_case("inference.onnx"))
        .or_else(|| onnx.iter().find(|(p, _)| p.to_ascii_lowercase().contains("rec")))
        .or_else(|| onnx.iter().find(|(p, _)| !p.to_ascii_lowercase().contains("det")))
        .ok_or_else(|| "This repository does not contain a compatible ONNX OCR model".to_string())?;

    let dict = entries
        .iter()
        .find(|(p, _)| p.eq_ignore_ascii_case("inference.yml") || p.eq_ignore_ascii_case("inference.yaml"))
        .or_else(|| entries.iter().find(|(p, _)| {
            let l = p.to_ascii_lowercase();
            (l.ends_with(".yml") || l.ends_with(".yaml")) && !l.contains("det")
        }))
        .or_else(|| entries.iter().find(|(p, _)| {
            let l = p.to_ascii_lowercase();
            l.ends_with(".txt") && (l.contains("dict") || l.contains("key") || l.contains("char"))
        }))
        .ok_or_else(|| "This repository does not include a character dictionary (inference.yml or dict.txt)".to_string())?;

    let det = onnx.iter().find(|(p, _)| p.to_ascii_lowercase().contains("det") && p != &rec.0);

    let mut out = Vec::new();
    if let Some((path, size)) = det {
        out.push(RemoteFile {
            target: "find.onnx".into(),
            url: url_of(path),
            size: *size,
            digest: None,
            plain_dict: false,
        });
    } else if let Some(d) = default_detector() {
        out.push(d);
    }

    out.push(RemoteFile {
        target: "read.onnx".into(),
        url: url_of(&rec.0),
        size: rec.1,
        digest: None,
        plain_dict: false,
    });
    out.push(RemoteFile {
        target: "signs.yml".into(),
        url: url_of(&dict.0),
        size: dict.1,
        digest: None,
        plain_dict: dict.0.to_ascii_lowercase().ends_with(".txt"),
    });
    Ok(out)
}

/// Convert a line-per-character dictionary `.txt` into the `character_dict:` YAML
/// format that `ml::ocr` expects.
pub(crate) fn dict_txt_to_yml(raw: &str) -> String {
    let mut out = String::from("PostProcess:\n  character_dict:\n");
    for line in raw.lines() {
        let s = line.trim_end_matches('\r');
        if s.is_empty() {
            continue;
        }
        let escaped = s.replace('\'', "''");
        out.push_str("  - '");
        out.push_str(&escaped);
        out.push_str("'\n");
    }
    out
}

pub(crate) const META: &str = "meta.json";

fn write_meta(dir: &Path, r: &Remote) -> std::io::Result<()> {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ");
    let langs: Vec<String> = r.languages.iter().map(|l| format!("\"{}\"", esc(l))).collect();
    let body = format!(
        "{{\n  \"name\": \"{}\",\n  \"about\": \"{}\",\n  \"source\": \"{}\",\n  \"repo\": \"{}\",\n  \"languages\": [{}]\n}}\n",
        esc(&r.name),
        esc(&r.about),
        esc(r.source),
        esc(&r.repo),
        langs.join(", ")
    );
    fs::write(dir.join(META), body)
}

/// Read saved metadata (`name`, `about`, `source`, `languages`) for a browsed or custom model folder.
pub(crate) fn read_meta(dir: &Path) -> Option<(String, String, String, Vec<String>)> {
    let text = fs::read_to_string(dir.join(META)).ok()?;
    let j = Json::read(&text)?;
    let name = j.get("name").str().to_string();
    if name.is_empty() {
        return None;
    }
    let langs = j.get("languages").list().iter().map(|l| l.str().to_string()).filter(|s| !s.is_empty()).collect();
    Some((name, j.get("about").str().to_string(), j.get("source").str().to_string(), langs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curated_marketplace_covers_all_categories_on_hugging_face() {
        let all = curated_extra("All");
        assert!(all.iter().any(|r| r.kind == OCR && r.source == "Hugging Face"));
        assert!(all.iter().any(|r| r.kind == STT && r.source == "Hugging Face" && r.repo == "TelegramMessenger/TinyASR"));
        assert!(all.iter().any(|r| r.kind == TTS && r.source == "Hugging Face" && r.repo == "rhasspy/piper-voices"));
        assert_eq!(curated_extra("STT").iter().filter(|r| r.kind != STT).count(), 0);
        assert_eq!(curated_extra("TTS").iter().filter(|r| r.kind != TTS).count(), 0);
    }

    #[test]
    fn parses_huggingface_ocr_models() {
        let json = r#"[
            {"id": "PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx", "downloads": 12450, "likes": 18, "tags": ["onnx"]},
            {"id": "PaddlePaddle/PP-OCRv6_tiny_det_onnx", "downloads": 99999, "likes": 40, "tags": ["onnx"]},
            {"id": "community/rapidocr-ja-onnx", "downloads": 320, "likes": 4, "tags": ["onnx"]},
            {"id": "microsoft/trocr-base-printed-onnx", "downloads": 50000, "likes": 100, "tags": ["onnx"]}
        ]"#;
        let found = parse_hf_ocr(json);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id, "paddlepaddle-latin-pp-ocrv5-mobile-rec-onnx");
        assert!(found[0].verified);
        assert_eq!(found[0].source, "Hugging Face");
        assert_eq!(found[1].repo, "community/rapidocr-ja-onnx");
        assert!(!found[1].verified);
    }

    #[test]
    fn converts_plain_dict_to_yaml() {
        let yml = dict_txt_to_yml("a\n'\nb\n");
        assert!(yml.contains("character_dict:\n  - 'a'\n  - ''''\n  - 'b'\n"));
    }

    #[test]
    fn picks_onnx_and_dict_from_tree() {
        let entries = vec![
            ("README.md".into(), 1200),
            ("inference.onnx".into(), 8_000_000),
            ("inference.yml".into(), 5000),
        ];
        let files = pick_ocr_files(&entries, |p| format!("https://example.com/{p}")).unwrap();
        let targets: Vec<&str> = files.iter().map(|f| f.target.as_str()).collect();
        assert_eq!(targets, ["find.onnx", "read.onnx", "signs.yml"]);
    }
}
