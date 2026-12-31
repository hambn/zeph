//! Models: networks that others trained and published, fetched when the user
//! wants one. Each kind has a folder for itself, and in it each model has one.
//!
//! Which there are is in `models.json`. It is built in, and a newer one may be
//! fetched from where Zeph is published, so that better models can be had
//! without a new version. A model counts only as it was tried: by its digests.
//! Folders that somebody made by hand, or downloaded from Browse sources,
//! count too.

pub mod browse;
pub use browse::{KINDS, Remote, SOURCES};

use crate::json::Json;
use crate::{dirs, folders, net, os, sha256};
use std::fs;
use std::path::{Path, PathBuf};

/// Those that find text in pictures, videos and documents.
pub const OCR: &str = "ocr";
/// Speech-to-text models (Telegram TinyASR INT4 streaming models).
pub const STT: &str = "stt";
/// Text-to-speech neural voice models (Piper VITS ONNX).
pub const TTS: &str = "tts";

pub(crate) const BUILT_IN: &str = include_str!("../models.json");
/// Another place can be named while building, to try this without publishing.
const PLACE: &str = match option_env!("ZEPH_MODELS") {
    Some(place) => place,
    None => "https://raw.githubusercontent.com/hambn/zeph/main/apps/desktop/crates/engine/src/models.json",
};
/// What this version can run. A model that needs more is not offered.
const ABLE: f64 = 1.0;
/// More than any model should ever be.
pub(crate) const MOST: u64 = 512 << 20;
/// In the folder of each that was fetched: what it was then.
pub(crate) const MADE: &str = "made";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Part {
    pub(crate) name: String,
    pub(crate) url: String,
    pub(crate) size: u64,
    pub(crate) digest: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub kind: String,
    /// The name of its folder, and in the settings.
    pub id: String,
    pub name: String,
    pub about: String,
    /// Where it came from ("Recommended", "Hugging Face · PaddleOCR", "Local", …).
    pub source: String,
    /// Whether it does well alone. The others add to one of these.
    pub base: bool,
    recommended: bool,
    languages: Vec<String>,
    /// Empty for one downloaded from Browse or placed there by hand.
    pub(crate) parts: Vec<Part>,
}

/// One that should be fetched, and which one it takes the place of.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub to: Model,
    pub from: Option<String>,
}

/// Every model that there is of a kind: recommended ones plus downloaded/local ones.
pub fn all(kind: &str) -> Vec<Model> {
    Shelf::new(kind).all()
}

/// Only the models of `kind` that are downloaded and ready on disk.
pub fn downloaded(kind: &str) -> Vec<Model> {
    let s = Shelf::new(kind);
    s.all().into_iter().filter(|m| s.has(&m.id)).collect()
}

/// Those to begin with: the best one for all, and those for other letters that
/// this computer is set to.
pub fn best(kind: &str) -> Vec<String> {
    Shelf::new(kind).begin()
}

/// The folders of those that are chosen and there.
pub fn chosen(kind: &str, ids: &[&str]) -> Vec<PathBuf> {
    let s = Shelf::new(kind);
    // The larger of two that do the same is the better one.
    let mut v: Vec<Model> = s.all().into_iter().filter(|m| ids.contains(&m.id.as_str()) && s.has(&m.id)).collect();
    v.sort_by_key(|m| (!m.base, std::cmp::Reverse(m.size())));
    v.iter().map(|m| s.dir.join(&m.id)).collect()
}

/// What is newer or better than what is here. Asks where Zeph is published.
pub fn look(kind: &str, ids: &[&str]) -> Result<Vec<Change>, String> {
    match net::fetch(PLACE) {
        // A new list may only be there once this version is, too.
        Ok(t) if version(&t) > version(BUILT_IN) => {
            let to = folders::made(folders::MODELS).join("models.json");
            dirs::write(&to, t.as_bytes()).map_err(|e| format!("It could not be kept: {e}"))?;
        }
        Ok(_) => {}
        Err(e) if e == net::NOTHING => {}
        Err(e) => return Err(e),
    }
    Ok(Shelf::new(kind).changes(ids))
}

impl Model {
    pub fn is_here(&self) -> bool {
        Shelf::new(&self.kind).has(&self.id)
    }

    /// Whether it is for a language of this computer.
    fn fits(&self, mine: &[String]) -> bool {
        self.languages.iter().any(|l| mine.contains(l))
    }

    /// Language codes associated with this model (e.g. `["en", "fa"]`).
    pub fn languages(&self) -> &[String] {
        &self.languages
    }

    /// How much is fetched for it, or its actual size on disk if installed from Browse/local.
    pub fn size(&self) -> u64 {
        if !self.parts.is_empty() {
            self.parts.iter().map(|p| p.size).sum()
        } else {
            self.disk_size()
        }
    }

    /// Total bytes on disk in this model's folder.
    pub fn disk_size(&self) -> u64 {
        fs::read_dir(self.folder())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.metadata().ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum()
    }

    pub fn folder(&self) -> PathBuf {
        Shelf::new(&self.kind).dir.join(&self.id)
    }

    /// Whether it is part of the built-in/curated Recommended catalog.
    pub fn is_known(&self) -> bool {
        !self.parts.is_empty()
    }

    /// Whether it was downloaded from an online Browse registry (has `meta.json`).
    pub fn is_browsed(&self) -> bool {
        !self.is_known() && !self.source.is_empty() && self.source != "Local"
    }

    /// Fetch it, and say how much came by now. Ends when that says no. It is
    /// there as a whole or not at all.
    pub fn fetch(&self, tell: &mut dyn FnMut(u64) -> bool) -> Result<(), String> {
        folders::made(folders::MODELS);
        let s = Shelf::new(&self.kind);
        dirs::private(&s.dir).map_err(|e| format!("It could not be kept: {e}"))?;
        s.fetch(self, tell)
    }

    pub fn remove(&self) -> std::io::Result<()> {
        // Known or browsed models can be fetched again; manually placed ones go to trash.
        if self.is_known() || self.is_browsed() {
            fs::remove_dir_all(self.folder())
        } else {
            crate::files::trash(&dirs::text(&self.folder()))
        }
    }
}

impl Change {
    /// Put it in place. What it takes the place of goes once it is there.
    pub fn make(&self, tell: &mut dyn FnMut(u64) -> bool) -> Result<(), String> {
        if !self.to.is_here() || self.from.is_none() {
            self.to.fetch(tell)?;
        }
        if let Some(from) = &self.from {
            let _ = fs::remove_dir_all(Shelf::new(&self.to.kind).dir.join(from));
        }
        Ok(())
    }

    /// The same for the list of those that are chosen.
    pub fn apply(&self, ids: &mut Vec<String>) {
        if let Some(i) = self.from.as_ref().and_then(|f| ids.iter().position(|i| i == f)) {
            ids[i] = self.to.id.clone();
        }
    }
}

fn version(text: &str) -> f64 {
    Json::read(text).and_then(|j| j.get("version").num()).unwrap_or(0.0)
}

pub(crate) fn read(text: &str, kind: &str) -> Vec<Model> {
    let Some(j) = Json::read(text) else { return Vec::new() };
    let mut v: Vec<Model> = j.get(kind).list().iter().filter_map(|m| model(m, kind)).collect();
    v.sort_by_key(|m| (!m.base, !m.recommended));
    v
}

/// Nothing that could end up elsewhere, or come unseen, is taken from a list.
fn model(j: &Json, kind: &str) -> Option<Model> {
    let plain = |t: &str| !t.is_empty() && !t.starts_with('.') && t.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-_.".contains(&c));
    let yes = |k: &str| *j.get(k) == Json::Bool(true);
    let words = |k: &str| j.get(k).list().iter().map(|l| l.str().to_string()).collect();
    let parts: Option<Vec<Part>> = j.get("files").list().iter().map(|f| {
        let p = Part { name: f.get("name").str().into(), url: f.get("url").str().into(), size: f.get("size").num()? as u64, digest: f.get("sha256").str().to_lowercase() };
        (plain(&p.name) && p.name != MADE && p.url.starts_with("https://") && p.digest.len() == 64).then_some(p)
    }).collect();
    let m = Model {
        kind: kind.into(),
        id: j.get("id").str().into(),
        name: j.get("name").str().into(),
        about: j.get("about").str().into(),
        source: "Recommended".into(),
        base: yes("base"),
        recommended: yes("recommended"),
        languages: words("languages"),
        parts: parts?,
    };
    let good = plain(&m.id) && !m.name.is_empty() && !m.parts.is_empty() && m.size() <= MOST && j.get("needs").num().unwrap_or(1.0) <= ABLE;
    good.then_some(m)
}

/// The models of one kind that are known and that are here.
pub(crate) struct Shelf {
    kind: String,
    pub(crate) dir: PathBuf,
    list: Vec<Model>,
    mine: Vec<String>,
}

impl Shelf {
    pub(crate) fn new(kind: &str) -> Shelf {
        let kept = fs::read_to_string(folders::now(folders::MODELS).join("models.json")).unwrap_or_default();
        let text = if version(&kept) > version(BUILT_IN) { &kept } else { BUILT_IN };
        let dir = if kind == OCR { folders::now(folders::OCR) } else { folders::now(folders::MODELS).join(kind) };
        Shelf { kind: kind.into(), dir, list: read(text, kind), mine: os::languages::mine() }
    }

    pub(crate) fn has(&self, id: &str) -> bool {
        is_model(&self.kind, &self.dir.join(id))
    }

    /// Those of the list, and those that were downloaded from Browse or put there by hand.
    fn all(&self) -> Vec<Model> {
        let mut v = self.list.clone();
        // What fits the languages here comes before the others of its sort.
        v.sort_by_key(|m| (!m.base, !m.fits(&self.mine), !m.recommended));
        let mut own: Vec<String> = fs::read_dir(&self.dir).into_iter().flatten().flatten().filter(|e| is_model(&self.kind, &e.path())).filter_map(|e| e.file_name().into_string().ok()).collect();
        own.retain(|n| !n.starts_with('.') && !n.contains(',') && !v.iter().any(|m| m.id == *n));
        own.sort();
        v.extend(own.into_iter().map(|id| {
            let folder = self.dir.join(&id);
            let base = self.kind != OCR || folder.join("find.onnx").is_file();
            let (name, about, source, languages) = browse::read_meta(&folder).unwrap_or_else(|| (id.clone(), "One that you put there".into(), "Local".into(), Vec::new()));
            Model { kind: self.kind.clone(), name, id, about, source, base, recommended: false, languages, parts: Vec::new() }
        }));
        v
    }

    fn begin(&self) -> Vec<String> {
        let first = self.best().map(|m| &m.id);
        self.list.iter().filter(|m| Some(&m.id) == first || !m.base && m.fits(&self.mine)).map(|m| m.id.clone()).collect()
    }

    /// The best one for all.
    fn best(&self) -> Option<&Model> {
        self.list.iter().filter(|m| m.base && (m.recommended || m.fits(&self.mine))).min_by_key(|m| (!m.fits(&self.mine), !m.recommended))
    }

    /// What was written down when it was fetched.
    fn made(&self, id: &str) -> Option<String> {
        fs::read_to_string(self.dir.join(id).join(MADE)).ok()
    }

    fn changes(&self, ids: &[&str]) -> Vec<Change> {
        let mut v: Vec<Change> = Vec::new();
        for id in ids.iter().filter(|i| self.has(i)) {
            let Some(made) = self.made(id) else { continue };
            // It was taken because it was the best one, and now that is another.
            let better = self.best().filter(|b| b.id != *id && made.lines().any(|l| l == BEST));
            if let Some(b) = better {
                if !v.iter().any(|c| c.to.id == b.id) {
                    v.push(Change { to: b.clone(), from: Some(id.to_string()) });
                }
            } else if let Some(m) = self.list.iter().find(|m| m.id == *id && m.parts.iter().any(|p| !made.lines().any(|l| l == p.digest))) {
                v.push(Change { to: m.clone(), from: None });
            }
        }
        v
    }

    fn fetch(&self, m: &Model, tell: &mut dyn FnMut(u64) -> bool) -> Result<(), String> {
        let not = |e: std::io::Error| format!("It could not be kept: {e}");
        // The launcher and the window may both be at it.
        let part = self.dir.join(format!(".{}-{}", m.id, std::process::id()));
        // What was left where a program ended on the way.
        for e in fs::read_dir(&self.dir).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with('.')) {
            if e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t.as_secs() > 3600)) {
                let _ = fs::remove_dir_all(e.path());
            }
        }
        let _ = fs::remove_dir_all(&part);
        dirs::private(&part).map_err(not)?;
        let r = (|| {
            let mut done = 0;
            for p in &m.parts {
                let to = part.join(&p.name);
                // Some models have a part in common.
                if !self.alike(p, &to) {
                    net::save(&p.url, &to, p.size, &mut |n| tell(done + n.min(p.size)))?;
                    if digest(&to).map_err(not)? != p.digest {
                        return Err("What came is not what was published, so it was thrown away".into());
                    }
                }
                done += p.size;
            }
            let made: String = m.parts.iter().map(|p| format!("{}\n", p.digest)).collect();
            let best = if self.best().is_some_and(|b| b.id == m.id) { format!("{BEST}\n") } else { String::new() };
            fs::write(part.join(MADE), made + &best).map_err(not)?;
            let to = self.dir.join(&m.id);
            if to.exists() {
                fs::remove_dir_all(&to).map_err(not)?;
            }
            fs::rename(&part, &to).map_err(not)
        })();
        let _ = fs::remove_dir_all(&part);
        r
    }

    /// Take a part from another model that has the same one.
    pub(crate) fn alike(&self, p: &Part, to: &Path) -> bool {
        let others = fs::read_dir(&self.dir).into_iter().flatten().flatten().filter(|e| self.made(&e.file_name().to_string_lossy()).is_some_and(|m| m.lines().any(|l| l == p.digest)));
        others.map(|e| e.path().join(&p.name)).any(|f| digest(&f).is_ok_and(|d| d == p.digest) && fs::copy(&f, to).is_ok())
    }
}

/// In what was written down: it was the recommended one.
const BEST: &str = "recommended";

fn is_model(kind: &str, dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    match kind {
        STT => {
            let mut has_tzf = false;
            let mut has_vad = false;
            for e in fs::read_dir(dir).into_iter().flatten().flatten() {
                if !e.path().is_file() {
                    continue;
                }
                let lower = e.file_name().to_string_lossy().to_ascii_lowercase();
                if lower.ends_with(".tzf") || lower.ends_with(".tzf.gz") {
                    has_tzf = true;
                } else if lower.contains("vad") && (lower.ends_with(".onnx") || lower.ends_with(".onnx.gz")) {
                    has_vad = true;
                }
            }
            has_tzf && has_vad
        }
        TTS => {
            let mut has_onnx = false;
            let mut has_cfg = false;
            for e in fs::read_dir(dir).into_iter().flatten().flatten() {
                if !e.path().is_file() {
                    continue;
                }
                let lower = e.file_name().to_string_lossy().to_ascii_lowercase();
                if lower.ends_with(".onnx") {
                    has_onnx = true;
                } else if lower.ends_with(".onnx.json") {
                    has_cfg = true;
                }
            }
            has_onnx && has_cfg
        }
        _ => ["read.onnx", "signs.yml"].iter().all(|f| dir.join(f).is_file()),
    }
}

pub(crate) fn digest(p: &Path) -> std::io::Result<String> {
    Ok(sha256::hex(&sys::Map::file(p)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelf(name: &str, list: Vec<Model>) -> Shelf {
        let dir = std::env::temp_dir().join(format!("zeph-models-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Shelf { kind: OCR.into(), dir, list, mine: vec!["en".into()] }
    }

    fn put(s: &Shelf, m: &Model, best: bool) {
        let d = s.dir.join(&m.id);
        fs::create_dir_all(&d).unwrap();
        ["read.onnx", "signs.yml"].iter().for_each(|f| fs::write(d.join(f), "x").unwrap());
        let made: String = m.parts.iter().map(|p| format!("{}\n", p.digest)).collect();
        fs::write(d.join(MADE), made + if best { BEST } else { "" }).unwrap();
    }

    #[test]
    fn the_list_can_be_read() {
        let v = read(BUILT_IN, OCR);
        let j = Json::read(BUILT_IN).unwrap();
        assert_eq!(v.len(), j.get(OCR).list().len(), "none of it is refused");
        assert_eq!(v.iter().filter(|m| m.recommended).count(), 1);
        assert!(v[0].recommended && v[0].base && v[0].size() < 7 << 20);
        for m in &v {
            let names: Vec<&str> = m.parts.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(names, ["find.onnx", "read.onnx", "signs.yml"], "{}", m.id);
            // A link to what may change later could bring something else.
            assert!(m.parts.iter().all(|p| p.url.split('/').any(|w| w.len() == 40 && w.bytes().all(|c| c.is_ascii_hexdigit()))), "{}", m.id);
        }
    }

    #[test]
    fn takes_nothing_odd() {
        let with = |id: &str, file: &str, url: &str, needs: &str| read(&format!(r#"{{"ocr":[{{"id":"{id}","name":"N","needs":{needs},"files":[{{"name":"{file}","url":"{url}","size":3,"sha256":"{}"}}]}}]}}"#, "a".repeat(64)), OCR).len();
        assert_eq!(with("a", "f.onnx", "https://a", "1"), 1);
        assert_eq!([with("../a", "f", "https://a", "1"), with("a", "../f", "https://a", "1"), with("a", "made", "https://a", "1"), with("a", "f", "http://a", "1"), with("a", "f", "https://a", "2"), with("", "f", "https://a", "1")], [0; 6]);
    }

    #[test]
    fn knows_what_is_newer() {
        let mut v = read(BUILT_IN, OCR);
        let s = shelf("newer", v.clone());
        put(&s, &v[0], true);
        put(&s, &v[1], false);
        assert_eq!(s.changes(&["quick", "exact", "greek"]), []);
        // The same model, made better.
        v[1].parts[0].digest = "b".repeat(64);
        let s = Shelf { list: v.clone(), ..s };
        assert_eq!(s.changes(&["quick", "exact"]), [Change { to: v[1].clone(), from: None }]);
        assert_eq!(s.changes(&["quick"]), [], "only for those that are used");
        // Another one is recommended now. Who chose one for themselves keeps it.
        let new = Model { id: "swift".into(), ..v[0].clone() };
        v[0].recommended = false;
        v.push(new.clone());
        let s = Shelf { list: v.clone(), ..s };
        let c = s.changes(&["quick", "exact"]);
        assert_eq!(c, [Change { to: new, from: Some("quick".into()) }, Change { to: v[1].clone(), from: None }]);
        let mut ids = vec!["quick".to_string(), "exact".into()];
        c.iter().for_each(|c| c.apply(&mut ids));
        assert_eq!(ids, ["swift", "exact"]);
        fs::remove_dir_all(s.dir).unwrap();
    }

    #[test]
    fn lists_own_ones_too() {
        let v = read(BUILT_IN, OCR);
        let s = shelf("own", v.clone());
        put(&s, &Model { id: "mine".into(), parts: Vec::new(), ..v[0].clone() }, false);
        fs::create_dir_all(s.dir.join("empty")).unwrap();
        let all = s.all();
        assert_eq!((all.len(), all.last().unwrap().id.as_str(), all.last().unwrap().is_known()), (v.len() + 1, "mine", false));
        // What fits the languages of the computer is recommended.
        let s = Shelf { mine: vec!["fa".into()], ..s };
        let v = s.all();
        assert_eq!(s.begin(), ["quick", "arabic"]);
        assert_eq!(v[2].id, "arabic");
        let s = Shelf { mine: vec!["ja".into(), "en".into()], ..s };
        assert_eq!((s.begin(), s.all()[0].id.as_str()), (vec!["exact".to_string()], "exact"));
        fs::remove_dir_all(s.dir).unwrap();
    }

    /// Asks the real place. Only by hand: `cargo test -p engine -- --ignored a_real_one`.
    #[test]
    #[ignore]
    fn a_real_one() {
        let s = shelf("real", read(BUILT_IN, OCR));
        let mut told = Vec::new();
        s.fetch(&s.list[0], &mut |n| {
            told.push(n);
            true
        }).unwrap();
        assert!(s.has("quick") && told.is_sorted() && s.changes(&["quick"]).is_empty());
        assert_eq!(s.fetch(&s.list[1], &mut |n| n < 1 << 20), Err(net::STOPPED.into()));
        assert_eq!(fs::read_dir(&s.dir).unwrap().count(), 1);
        fs::remove_dir_all(s.dir).unwrap();
    }

    #[test]
    fn is_there_whole_or_not_at_all() {
        let mut v = read(BUILT_IN, OCR);
        let s = shelf("whole", v.clone());
        // Another has the same parts, so that nothing has to be fetched.
        v[0].parts.iter_mut().for_each(|p| p.digest = sha256::hex(p.name.as_bytes()));
        put(&s, &Model { id: "other".into(), ..v[0].clone() }, false);
        for p in &v[0].parts {
            fs::write(s.dir.join("other").join(&p.name), &p.name).unwrap();
        }
        s.fetch(&v[0], &mut |_| true).unwrap();
        assert!(s.has("quick") && s.made("quick").unwrap().ends_with("recommended\n"));
        v[0].parts[2].url = "https://localhost:1/".into();
        v[0].parts[2].digest = "c".repeat(64);
        assert!(s.fetch(&v[0], &mut |_| true).is_err());
        assert!(s.has("quick") && fs::read_dir(&s.dir).unwrap().count() == 2, "the old one stays, and nothing half made");
        fs::remove_dir_all(s.dir).unwrap();
    }
}
