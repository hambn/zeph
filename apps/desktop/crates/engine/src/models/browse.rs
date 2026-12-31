//! Browsing and downloading models from external registries (Hugging Face,
//! ModelScope, and extended curated entries).

use super::{BUILT_IN, MADE, MOST, Model, OCR, Part, Shelf, read};
use crate::json::Json;
use crate::{dirs, net};
use std::fs;
use std::path::Path;

/// Sources the user can browse and search across.
pub const SOURCES: &[&str] = &[
    "All",
    "PaddleOCR",
    "Community",
    "ModelScope",
];

/// A model discovered from an online registry or extended catalog.
#[derive(Clone, Debug, PartialEq)]
pub struct Remote {
    /// Sanitized local folder id under `models/<kind>/`.
    pub id: String,
    /// Upstream repository identifier (e.g. `PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx`).
    pub repo: String,
    pub name: String,
    pub about: String,
    pub source: &'static str,
    pub downloads: u64,
    pub likes: u64,
    pub kind: String,
    /// True for officially tested Zeph-compatible ONNX recognition models.
    pub verified: bool,
}

impl Remote {
    /// Whether a model with this id is already downloaded locally.
    pub fn is_here(&self) -> bool {
        Shelf::new(&self.kind).has(&self.id)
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

/// Curated Zeph-compatible ONNX OCR models beyond the main Recommended list so
/// Browse is useful immediately even before hitting the network.
pub fn curated_extra(kind: &str) -> Vec<Remote> {
    if kind != OCR {
        return Vec::new();
    }
    let items = [
        (
            "PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx",
            "Latin (PP-OCRv5)",
            "Extended European Latin scripts with diacritics (French, German, Spanish, Polish, Czech, Vietnamese)",
        ),
        (
            "PaddlePaddle/eslav_PP-OCRv5_mobile_rec_onnx",
            "East Slavic (PP-OCRv5)",
            "Russian, Ukrainian and Belarusian recognition model",
        ),
        (
            "PaddlePaddle/en_PP-OCRv5_mobile_rec_onnx",
            "English (PP-OCRv5)",
            "Dedicated English text recognition model",
        ),
        (
            "PaddlePaddle/korean_PP-OCRv5_mobile_rec_onnx",
            "Korean (PP-OCRv5)",
            "Korean Hangul and English recognition model",
        ),
        (
            "PaddlePaddle/devanagari_PP-OCRv5_mobile_rec_onnx",
            "Devanagari (PP-OCRv5)",
            "Hindi, Marathi, Nepali and Sanskrit recognition model",
        ),
        (
            "PaddlePaddle/th_PP-OCRv5_mobile_rec_onnx",
            "Thai (PP-OCRv5)",
            "Thai script recognition model",
        ),
        (
            "PaddlePaddle/el_PP-OCRv5_mobile_rec_onnx",
            "Greek (PP-OCRv5)",
            "Greek script recognition model",
        ),
        (
            "PaddlePaddle/arabic_PP-OCRv5_mobile_rec_onnx",
            "Arabic & Persian (PP-OCRv5)",
            "Arabic, Persian (Farsi) and Urdu recognition model",
        ),
        (
            "PaddlePaddle/PP-OCRv5_mobile_rec_onnx",
            "Multilingual Mobile (PP-OCRv5)",
            "Chinese, English and Japanese mobile recognition model",
        ),
        (
            "PaddlePaddle/PP-OCRv5_server_rec_onnx",
            "Multilingual Server (PP-OCRv5)",
            "High-accuracy Chinese, English and Japanese server recognition model",
        ),
    ];
    items
        .into_iter()
        .map(|(repo, name, about)| Remote {
            id: slug(repo),
            repo: repo.into(),
            name: name.into(),
            about: about.into(),
            source: SOURCES[1],
            downloads: 0,
            likes: 0,
            kind: OCR.into(),
            verified: true,
        })
        .collect()
}

/// Search across one or all remote model sources for `kind`.
pub fn search(kind: &str, source: &str, query: &str) -> Result<Vec<Remote>, String> {
    if kind != OCR {
        return Ok(Vec::new());
    }
    let q = query.trim();
    let all = source.is_empty() || source == SOURCES[0];
    let mut results = Vec::new();
    let mut errors = Vec::new();
    let mut any_ok = false;

    if all || source == SOURCES[1] {
        match search_hf_paddle(q) {
            Ok(v) => {
                any_ok = true;
                results.extend(v);
            }
            Err(e) => errors.push(e),
        }
    }
    if all || source == SOURCES[2] {
        match search_hf_community(q) {
            Ok(v) => {
                any_ok = true;
                results.extend(v);
            }
            Err(e) => errors.push(e),
        }
    }
    if all || source == SOURCES[3] {
        match search_modelscope(q) {
            Ok(v) => {
                any_ok = true;
                results.extend(v);
            }
            Err(e) => errors.push(e),
        }
    }

    // Merge matching curated entries if they weren't already returned.
    if all || source == SOURCES[1] {
        let ql = q.to_lowercase();
        for c in curated_extra(kind) {
            let matches = ql.is_empty()
                || c.name.to_lowercase().contains(&ql)
                || c.about.to_lowercase().contains(&ql)
                || c.repo.to_lowercase().contains(&ql);
            if matches && !results.iter().any(|r| r.repo.eq_ignore_ascii_case(&c.repo)) {
                results.push(c);
            }
        }
    }

    if !any_ok && results.is_empty() {
        return Err(errors.into_iter().next().unwrap_or_else(|| "No sources could be reached".into()));
    }

    // Deduplicate by repo (case-insensitive) and sort by downloads descending.
    let mut dedup: Vec<Remote> = Vec::with_capacity(results.len());
    for r in results {
        if !dedup.iter().any(|d| d.repo.eq_ignore_ascii_case(&r.repo)) {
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

fn search_hf_paddle(query: &str) -> Result<Vec<Remote>, String> {
    let term = if query.is_empty() {
        "PP-OCR".to_string()
    } else if query.to_lowercase().contains("ocr") {
        query.to_string()
    } else {
        format!("PP-OCR {query}")
    };
    let url = format!("https://huggingface.co/api/models?author=PaddlePaddle&search={}&limit=40&sort=downloads&direction=-1", encode(&term));
    let body = net::fetch(&url)?;
    Ok(parse_hf(&body, SOURCES[1], true))
}

fn search_hf_community(query: &str) -> Result<Vec<Remote>, String> {
    let term = if query.is_empty() {
        "PP-OCR onnx".to_string()
    } else if query.to_lowercase().contains("pp-ocr") || query.to_lowercase().contains("ppocr") || query.to_lowercase().contains("rapidocr") {
        query.to_string()
    } else {
        format!("PP-OCR {query} onnx")
    };
    let url = format!("https://huggingface.co/api/models?search={}&limit=30&sort=downloads&direction=-1", encode(&term));
    let body = net::fetch(&url)?;
    Ok(parse_hf(&body, SOURCES[2], false))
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

pub(crate) fn parse_hf(body: &str, source: &'static str, paddle_only: bool) -> Vec<Remote> {
    let Some(Json::List(items)) = Json::read(body) else { return Vec::new() };
    let mut out = Vec::new();
    for item in items {
        let repo = item.get("id").str();
        if repo.is_empty() {
            continue;
        }
        let lower = repo.to_lowercase();
        let is_paddle = lower.starts_with("paddlepaddle/");
        if paddle_only && !is_paddle {
            continue;
        }
        if !paddle_only && is_paddle {
            continue;
        }
        let tags: Vec<&str> = item.get("tags").list().iter().map(|t| t.str()).collect();
        let has_onnx = lower.contains("onnx") || tags.iter().any(|t| t.eq_ignore_ascii_case("onnx"));
        if !has_onnx || !is_compatible_ocr_repo(&lower) {
            continue;
        }
        let downloads = item.get("downloads").num().unwrap_or(0.0).max(0.0) as u64;
        let likes = item.get("likes").num().unwrap_or(0.0).max(0.0) as u64;
        let mut about = repo.to_string();
        if downloads > 0 {
            about = format!("{repo} · {} downloads", count(downloads));
        }
        out.push(Remote {
            id: slug(repo),
            repo: repo.to_string(),
            name: nice_name(repo),
            about,
            source,
            downloads,
            likes,
            kind: OCR.into(),
            verified: is_paddle,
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
        let about = if !desc.is_empty() { format!("{repo} · {desc}") } else { repo.clone() };
        out.push(Remote {
            id: slug(&format!("ms-{repo}")),
            repo,
            name: nice_name(name),
            about,
            source: SOURCES[3],
            downloads,
            likes,
            kind: OCR.into(),
            verified: false,
        });
    }
    out
}

fn count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

struct RemoteFile {
    /// Target filename in the model directory (`find.onnx`, `read.onnx`, `signs.yml`).
    target: &'static str,
    url: String,
    size: u64,
    /// Optional known sha256 (for shared detector).
    digest: Option<String>,
    /// True if a plain newline character dict must be wrapped as YAML.
    plain_dict: bool,
}

/// Download a remote browsed model into the local `models/<kind>/<id>` folder,
/// running `verify` on the staged directory before installing so incompatible
/// models are never kept.
pub fn download(remote: &Remote, tell: &mut dyn FnMut(u64) -> bool, verify: &dyn Fn(&Path) -> Result<(), String>) -> Result<Model, String> {
    if remote.kind != OCR {
        return Err("Only OCR models can be downloaded yet".into());
    }
    let files = if remote.source == SOURCES[3] {
        resolve_modelscope(&remote.repo)?
    } else {
        resolve_hf(&remote.repo)?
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
            let to = part.join(f.target);
            let copied = f.digest.as_ref().is_some_and(|d| {
                let p = Part { name: f.target.into(), url: f.url.clone(), size: f.size, digest: d.clone() };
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
        // Verify that Zeph's ML runtime can actually load & execute the downloaded model.
        verify(&part).map_err(|e| format!("Not compatible with Zeph's OCR engine ({e})"))?;
        // Record metadata so the installed model keeps its nice name, description and source.
        write_meta(&part, remote).map_err(not)?;
        // Record digests in `made` so shared parts like `find.onnx` can be deduplicated.
        let mut made = String::new();
        for f in &files {
            if let Ok(d) = super::digest(&part.join(f.target)) {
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
        base: false,
        recommended: false,
        languages: Vec::new(),
        parts: Vec::new(),
    })
}

fn default_detector() -> Option<RemoteFile> {
    let quick = read(BUILT_IN, OCR).into_iter().find(|m| m.id == "quick")?;
    let find = quick.parts.into_iter().find(|p| p.name == "find.onnx")?;
    Some(RemoteFile {
        target: "find.onnx",
        url: find.url,
        size: find.size,
        digest: Some(find.digest),
        plain_dict: false,
    })
}

fn resolve_hf(repo: &str) -> Result<Vec<RemoteFile>, String> {
    let mut entries = fetch_hf_tree(repo, false)?;
    let has_onnx = entries.iter().any(|(p, _)| p.to_ascii_lowercase().ends_with(".onnx"));
    if !has_onnx {
        entries = fetch_hf_tree(repo, true)?;
    }
    pick_ocr_files(&entries, |path| format!("https://huggingface.co/{repo}/resolve/main/{path}"))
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

fn resolve_modelscope(repo: &str) -> Result<Vec<RemoteFile>, String> {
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
            target: "find.onnx",
            url: url_of(path),
            size: *size,
            digest: None,
            plain_dict: false,
        });
    } else if let Some(d) = default_detector() {
        out.push(d);
    }

    out.push(RemoteFile {
        target: "read.onnx",
        url: url_of(&rec.0),
        size: rec.1,
        digest: None,
        plain_dict: false,
    });
    out.push(RemoteFile {
        target: "signs.yml",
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
    let body = format!(
        "{{\n  \"name\": \"{}\",\n  \"about\": \"{}\",\n  \"source\": \"{}\",\n  \"repo\": \"{}\"\n}}\n",
        esc(&r.name),
        esc(&r.about),
        esc(r.source),
        esc(&r.repo)
    );
    fs::write(dir.join(META), body)
}

/// Read saved metadata (`name`, `about`, `source`) for a browsed or custom model folder.
pub(crate) fn read_meta(dir: &Path) -> Option<(String, String, String)> {
    let text = fs::read_to_string(dir.join(META)).ok()?;
    let j = Json::read(&text)?;
    let name = j.get("name").str().to_string();
    if name.is_empty() {
        return None;
    }
    Some((name, j.get("about").str().to_string(), j.get("source").str().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_huggingface_models() {
        let json = r#"[
            {"id": "PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx", "downloads": 12450, "likes": 18, "tags": ["onnx"]},
            {"id": "PaddlePaddle/PP-OCRv6_tiny_det_onnx", "downloads": 99999, "likes": 40, "tags": ["onnx"]},
            {"id": "community/rapidocr-ja-onnx", "downloads": 320, "likes": 4, "tags": ["onnx"]},
            {"id": "microsoft/trocr-base-printed-onnx", "downloads": 50000, "likes": 100, "tags": ["onnx"]}
        ]"#;
        let paddle = parse_hf(json, SOURCES[1], true);
        assert_eq!(paddle.len(), 1);
        assert_eq!(paddle[0].id, "paddlepaddle-latin-pp-ocrv5-mobile-rec-onnx");
        assert_eq!(paddle[0].name, "latin PP-OCRv5 mobile");
        assert!(paddle[0].verified);
        assert_eq!(paddle[0].downloads, 12450);

        let comm = parse_hf(json, SOURCES[2], false);
        assert_eq!(comm.len(), 1);
        assert_eq!(comm[0].repo, "community/rapidocr-ja-onnx");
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
        let targets: Vec<&str> = files.iter().map(|f| f.target).collect();
        assert_eq!(targets, ["find.onnx", "read.onnx", "signs.yml"]);
    }
}
