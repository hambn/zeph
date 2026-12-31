//! Local machine learning models in the settings window:
//! - Models → OCR / Speech to text / Text to speech:
//!   Downloaded (at top), Recommended (curated list — Telegram TinyASR for STT,
//!   PP-OCR for OCR, Piper VITS for TTS — no redundant tag), and Discover/Storage.
//! - Models → Discover (compact results and a detail page).
//! - Reusable per-tool downloaded-model selectors for Files, OCR, Clipboard, STT.

use super::parts::{Below, Control, Do, Group, Nav, Row};
use super::{ControlApp, News};
use crate::item::Icon;
use crate::models::{self, CHOSEN, CLIPBOARD_MODELS, OCR_MODELS, ON, STT_MODELS, TTS_MODELS};
use crate::prefs;
use crate::run;
use crate::ui::glyphs::Glyph;
use engine::models::{self as catalog, Change, Model, OCR, Remote, SOURCES, STT, TTS};
use engine::settings::Settings;
use engine::{dirs, files, folders, net};
use paint::canvas::Color;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

const NONE_OCR: &str = "Nothing can be read with OCR without a downloaded model";
const NONE_STT: &str = "Speech to text needs at least one downloaded TinyASR model";
pub const BROWSE_DRAFT: &str = "models.browse";

/// What is fetched right now.
pub struct Getting {
    pub names: String,
    pub got: u64,
    pub size: u64,
    pub stop: Arc<AtomicBool>,
}

/// "one, two and three"
fn joined(v: &[&str]) -> String {
    match v {
        [all @ .., last] if !all.is_empty() => format!("{} and {last}", all.join(", ")),
        v => v.concat(),
    }
}

fn kind_list<'a>(a: &'a ControlApp, kind: &str) -> &'a [(Model, bool)] {
    match kind {
        STT => &a.stt_models,
        TTS => &a.tts_models,
        _ => &a.models,
    }
}

fn kind_best<'a>(a: &'a ControlApp, kind: &str) -> &'a [String] {
    match kind {
        STT => &a.stt_best,
        TTS => &a.tts_best,
        _ => &a.best,
    }
}

fn verify_for_kind(kind: &str) -> fn(&Path) -> Result<(), String> {
    match kind {
        STT => ml::verify_stt_dir,
        TTS => ml::verify_tts_dir,
        _ => ml::verify_ocr_dir,
    }
}

impl ControlApp {
    pub(crate) fn installed_groups(&self) -> Vec<Group> {
        let mut groups = Vec::new();
        if let Some(r) = self.download_row() {
            groups.push(Group { title: "Download".into(), rows: vec![r] });
        }
        for (kind, label, key, page) in [
            (OCR, "OCR", models::OCR_ENABLED, Nav::Models),
            (STT, "Speech to text", models::STT_ENABLED, Nav::SttModels),
            (TTS, "Text to speech", models::TTS_ENABLED, Nav::TtsModels),
        ] {
            let available = kind != TTS || models::piper_available();
            let mut rows = Vec::new();
            if available {
                if let Some(p) = prefs::pref(key) {
                    let mut row = self.row_of(p);
                    row.title = format!("Enable {label}");
                    row.note = match kind {
                        OCR => "Read text from images, files and the clipboard",
                        STT => "Transcribe audio locally",
                        _ => "Read matching text aloud with Piper",
                    }
                    .into();
                    rows.push(row);
                }
            }
            for (m, _) in kind_list(self, kind).iter().filter(|(_, here)| *here) {
                let uses: Vec<_> =
                    [(CHOSEN, "Files"), (CLIPBOARD_MODELS, "Clipboard"), (OCR_MODELS, "OCR"), (STT_MODELS, "Transcription"), (TTS_MODELS, "Read aloud")]
                        .into_iter()
                        .filter_map(|(k, name)| self.is_used_for(kind, k, &m.id).then_some(name))
                        .collect();
                let note = if uses.is_empty() { "Installed".into() } else { format!("Selected for {}", uses.join(", ")) };
                let remove = Do::Ask(format!("Remove {}?", m.name), "Remove", Box::new(Do::DropModel(kind.into(), m.id.clone())));
                rows.push(Row::new(&m.name, note, Control::Value(files::size(self.installed_size(m)))).small(Glyph::Trash, remove));
            }
            if available {
                let count = kind_list(self, kind).iter().filter(|(_, here)| *here).count();
                let note = if count == 0 { "No models installed".into() } else { format!("{count} installed") };
                rows.push(Row::line(Glyph::Download, "Recommended models", note).button("Manage", Do::Go(page)));
            } else if !rows.is_empty() {
                rows.push(Row::line(Glyph::Volume, "Piper unavailable", "Install the Piper speech synthesizer to use these voices"));
            }
            if !rows.is_empty() {
                groups.push(Group { title: String::new(), rows });
            }
        }
        groups
    }

    pub(crate) fn storage_groups(&self) -> Vec<Group> {
        let dir = dirs::text(&folders::now(folders::MODELS));
        let mut rows = vec![
            Row::line(Glyph::Folder, "Models folder", dirs::short(&dir)).button("Open", Do::Open(dir)),
            Row::line(Glyph::Gear, "Storage location", "Move model files to another folder").button("Change", Do::Go(Nav::Data)),
        ];
        let ocr = dirs::text(&folders::now(folders::OCR));
        rows.push(Row::line(Glyph::Folder, "OCR folder", dirs::short(&ocr)).button("Open", Do::Open(ocr)));
        {
            let check_row = match &self.fresh {
                News::Unasked => Row::line(Glyph::Download, "OCR model updates", "Check whether newer versions of your recommended models are available")
                    .button("Check", Do::CheckModels),
                News::Busy(t) => Row::line(Glyph::Clock, *t, "You can go on with other things"),
                News::Same => Row::line(Glyph::Check, "Up to date", "Your downloaded models are the latest available").button("Check", Do::CheckModels),
                News::Newer(v) => ControlApp::changes(v),
                News::Failed(e) => {
                    let mut r = Row::line(Glyph::Download, "Could not check for updates", "").button("Try again", Do::CheckModels);
                    r.warn = e.clone();
                    r
                }
                News::Done => Row::line(Glyph::Check, "Updated", "The new models are in place"),
            };
            rows.push(check_row);
            if let Some(p) = prefs::pref(models::AUTO) {
                let mut r = self.row_of(p);
                r.icon = Some(Icon::Line(Glyph::Restart, Color(0xc8f0f2f6)));
                rows.push(r);
            }
        }

        vec![Group { title: "Storage and updates".into(), rows }]
    }

    /// Look at which models are installed locally across OCR, STT, and TTS.
    pub(super) fn look_at_models(&mut self) {
        self.installed_bytes.clear();
        let mut scan = |kind: &str| -> Vec<(Model, bool)> {
            catalog::all(kind)
                .into_iter()
                .map(|m| {
                    let here = m.is_here();
                    if here {
                        self.installed_bytes.insert((m.kind.clone(), m.id.clone()), m.disk_size());
                    }
                    (m, here)
                })
                .collect()
        };
        self.models = scan(OCR);
        self.best = catalog::best(OCR);
        self.stt_models = scan(STT);
        self.stt_best = catalog::best(STT);
        self.tts_models = scan(TTS);
        self.tts_best = catalog::best(TTS);
    }

    fn installed_size(&self, m: &Model) -> u64 {
        self.installed_bytes.get(&(m.kind.clone(), m.id.clone())).copied().unwrap_or_default()
    }

    /// Whether a model of `kind` is installed locally.
    pub fn is_model_installed(&self, kind: &str, id: &str) -> bool {
        kind_list(self, kind).iter().any(|(m, h)| *h && m.id == id)
    }

    /// Whether a model is installed and enabled for `key`.
    fn is_used_for(&self, kind: &str, key: &str, id: &str) -> bool {
        self.is_model_installed(kind, id) && models::chosen_for(&self.set, key).iter().any(|c| c == id)
    }

    /// Dedicated model page for OCR, STT (Telegram TinyASR), or TTS (Piper).
    ///
    /// Order:
    /// 1. **Downloaded** — every installed model on top for clean management.
    /// 2. **Recommended** — curated compatible models (no redundant "Recommended" tag).
    /// 3. **More models and storage** — Discover jump (pre-filtered), updates, folder.
    pub(crate) fn models_page_for(&self, kind: &'static str) -> Vec<Group> {
        let list = kind_list(self, kind);
        let best_ids = kind_best(self, kind);
        let (glyph, accent, cat_label, empty_title, empty_note, browse_note) = match kind {
            STT => (
                Glyph::Mic,
                Color::rgb(0x38bdf8),
                "STT",
                "No speech models installed",
                "Download a Telegram TinyASR pack below (~32 MB, 75 languages) or explore Discover",
                "Browse all 20+ Telegram TinyASR language packs on Hugging Face and GitHub",
            ),
            TTS => (
                Glyph::Volume,
                Color::rgb(0xa78bfa),
                "TTS",
                "No Text-to-Speech voices downloaded yet",
                "Download a Piper neural voice below or explore more voices in Discover",
                "Browse verified Piper VITS neural voices on Hugging Face",
            ),
            _ => (
                Glyph::Scan,
                Color::rgb(0x34d399),
                "OCR",
                "No OCR models installed",
                "Download a recommended model below or explore other models in Discover",
                "Search Hugging Face and ModelScope for Zeph-compatible OCR models",
            ),
        };

        let mut groups = Vec::new();
        if kind == TTS {
            let rows = list
                .iter()
                .filter(|(_, here)| *here)
                .map(|(m, _)| {
                    let used = self.is_used_for(TTS, TTS_MODELS, &m.id);
                    Row::new(&m.name, "Read matching text aloud", Control::Turn(Do::UseToolModel(TTS, TTS_MODELS, m.id.clone(), !used), used))
                })
                .collect::<Vec<_>>();
            if !rows.is_empty() {
                groups.push(Group { title: "Active voice".into(), rows });
            }
        }

        // 1. Downloaded models on top.
        let mut downloaded_rows = Vec::new();
        if let Some(row) = self.download_row() {
            downloaded_rows.push(row);
        }
        let installed: Vec<&Model> = list.iter().filter(|(_, here)| *here).map(|(m, _)| m).collect();
        if installed.is_empty() {
            let best: Vec<&Model> = list.iter().filter(|m| !m.1 && best_ids.contains(&m.0.id)).map(|m| &m.0).collect();
            let mut r = Row::line(glyph, empty_title, empty_note);
            if !best.is_empty() && self.getting.is_none() {
                let names = joined(&best.iter().map(|m| m.name.as_str()).collect::<Vec<_>>());
                let total: u64 = best.iter().map(|m| m.size()).sum();
                r = r.button(format!("Get {names}, {}", files::size(total)), Do::GetBest(kind));
            }
            downloaded_rows.push(r);
        } else {
            for m in &installed {
                let size = self.installed_size(m);
                let mut parts = Vec::new();
                if size > 0 {
                    parts.push(files::size(size));
                }
                if !m.source.is_empty() && m.source != "Recommended" {
                    parts.push(m.source.clone());
                }
                if !m.about.is_empty() {
                    parts.push(m.about.clone());
                }
                let drop = Do::DropModel(kind.into(), m.id.clone());
                let remove = Do::Ask(format!("Remove {}?", m.name), "Remove", Box::new(drop));
                let mut r = Row::new(&m.name, parts.join(" · "), Control::Value("Downloaded".into())).small(Glyph::Trash, remove);
                r.icon = Some(Icon::Line(glyph, accent));
                downloaded_rows.push(r);
            }
        }
        groups.push(Group { title: "Downloaded".into(), rows: downloaded_rows });

        // 2. Recommended models (curated list, no redundant "Recommended" tag on rows).
        let mut recommended_rows = Vec::new();
        for (m, here) in list {
            if !m.is_known() || *here {
                continue;
            }
            let note = format!("{}. {}", files::size(m.size()), m.about);
            let mut r = Row::new(&m.name, note, Control::None).button("Download", Do::GetModel(kind, m.id.clone()));
            r.icon = Some(Icon::Line(glyph, accent.fade(0.75)));
            recommended_rows.push(r);
        }
        if !recommended_rows.is_empty() {
            let heading = match kind {
                STT => "Recommended · Telegram TinyASR",
                TTS => "Recommended · Piper Voices",
                _ => "Recommended",
            };
            groups.push(Group { title: heading.into(), rows: recommended_rows });
        }

        // 3. Discover, updates & storage shortcut.
        let mut extra = Vec::new();
        extra.push(Row::line(Glyph::Globe, "More models", browse_note).button("Discover", Do::BrowseCategory(cat_label)));
        groups.push(Group { title: String::new(), rows: extra });

        groups
    }

    /// Filtered Discover items matching active Category, Registry, and live query.
    pub fn filtered_browse(&self) -> Vec<&Remote> {
        let kind_label = prefs::get(&self.set, "browse.kind");
        let want_kind = catalog::browse::kind_filter_key(kind_label);
        let source_name = prefs::get(&self.set, "browse.source");
        let query = self.text_of(BROWSE_DRAFT).trim().to_lowercase();

        self.browse_results
            .iter()
            .filter(|rm| {
                if rm.kind == TTS && !models::piper_available() {
                    return false;
                }
                if let Some(k) = want_kind
                    && rm.kind != k
                {
                    return false;
                }
                if source_name != SOURCES[0] && rm.source != source_name {
                    return false;
                }
                if !query.is_empty() {
                    let hay =
                        format!("{} {} {} {} {} {} {}", rm.name, rm.about, rm.repo, rm.author, rm.source, rm.runtime, rm.languages.join(" ")).to_lowercase();
                    if !query.split_whitespace().all(|w| hay.contains(w)) {
                        return false;
                    }
                }
                true
            })
            .collect()
    }

    /// Summary rows used by settings search (`control/find.rs`) for `Nav::Browse`.
    pub(crate) fn browse_search_rows(&self) -> Vec<Group> {
        let rows = vec![
            Row::new("Search Discover", "Search online by model name or language", Control::None),
            Row::new("Category", "Filter by tool", Control::None),
            Row::new("Registry", "Filter by Hugging Face, ModelScope or GitHub", Control::None),
        ];
        vec![Group { title: "Discover".into(), rows }]
    }

    /// Rows for picking which already-downloaded OCR models a tool uses.
    pub(crate) fn tool_model_rows(&self, key: &'static str) -> Vec<Row> {
        let installed: Vec<&Model> = self.models.iter().filter(|(_, here)| *here).map(|(m, _)| m).collect();
        let mut rows = Vec::new();
        if installed.is_empty() {
            if let Some(r) = self.download_row() {
                return vec![r];
            }
            let mut r = Row::new("No OCR models downloaded", "Install the recommended recognition models", Control::None)
                .button("Install recommended", Do::GetBest(OCR))
                .button("Browse", Do::Go(Nav::Models));
            r.warn = NONE_OCR.into();
            rows.push(r);
            return rows;
        }
        let any_used = installed.iter().any(|m| self.is_used_for(OCR, key, &m.id));
        let mut idle = !any_used && key == CHOSEN;
        for m in &installed {
            let used = self.is_used_for(OCR, key, &m.id);
            let note = if self.installed_size(m) > 0 {
                format!("{} on disk · {}", files::size(self.installed_size(m)), m.about)
            } else if !m.about.is_empty() {
                format!("Model · {}", m.about)
            } else {
                "Model".into()
            };
            let mut r = Row::new(&m.name, note, Control::Turn(Do::UseToolModel(OCR, key, m.id.clone(), !used), used));
            if std::mem::take(&mut idle) {
                r.warn = NONE_OCR.into();
            }
            rows.push(r);
        }
        rows.push(Row::new("More models", "Download, browse or remove OCR models", Control::None).button("Manage models", Do::Go(Nav::Models)));
        rows
    }

    /// Rows for picking which already-downloaded STT (TinyASR) model the STT tool uses.
    pub(crate) fn stt_model_rows(&self) -> Vec<Row> {
        let installed: Vec<&Model> = self.stt_models.iter().filter(|(_, here)| *here).map(|(m, _)| m).collect();
        let mut rows = Vec::new();
        if installed.is_empty() {
            if let Some(r) = self.download_row() {
                return vec![r];
            }
            let mut r = Row::new("No speech model installed", "Install the recommended language pack", Control::None)
                .button("Install recommended", Do::GetBest(STT))
                .button("Browse", Do::Go(Nav::SttModels));
            r.warn = NONE_STT.into();
            rows.push(r);
            return rows;
        }
        for m in &installed {
            let used = self.is_used_for(STT, STT_MODELS, &m.id);
            let note = if self.installed_size(m) > 0 { format!("{} on disk · {}", files::size(self.installed_size(m)), m.about) } else { m.about.clone() };
            rows.push(Row::new(&m.name, note, Control::Turn(Do::UseToolModel(STT, STT_MODELS, m.id.clone(), !used), used)));
        }
        rows.push(Row::new("More models", "Download more Telegram TinyASR language packs", Control::None).button("Manage models", Do::Go(Nav::SttModels)));
        rows
    }

    /// Reusable settings group for a tool that has a dedicated Models section.
    pub(crate) fn tool_models(&self, key: &'static str, title: &str, enabled: bool) -> Vec<Group> {
        if !enabled {
            return Vec::new();
        }
        vec![Group { title: title.into(), rows: self.tool_model_rows(key) }]
    }

    /// Progress bar row while a download is active.
    pub(super) fn download_row(&self) -> Option<Row> {
        let g = self.getting.as_ref()?;
        let mut r = Row::line(
            Glyph::Download,
            format!("Fetching {}", g.names),
            if g.size > 0 { format!("{} of {}", files::size(g.got), files::size(g.size)) } else { files::size(g.got) },
        );
        if g.size > 0 {
            r = r.below(Below::Bar((g.got as f32 / g.size.max(1) as f32).min(1.0), self.kit.accent));
        }
        Some(if g.stop.load(Relaxed) { r } else { r.button("Stop", Do::Halt) })
    }

    pub fn active_download(&self) -> Option<&Getting> {
        self.getting.as_ref()
    }

    pub(super) fn browse_open(&mut self, kind: String, id: String) {
        self.browse_detail = Some((kind, id));
        self.scroll.jump(0.0);
        self.dirty = true;
    }

    pub(super) fn browse_back(&mut self) {
        self.browse_detail = None;
        self.scroll.jump(0.0);
        self.dirty = true;
    }

    pub(super) fn browse_category(&mut self, cat: &'static str) {
        self.browse_clear();
        self.put("browse.kind", Some(cat));
        self.browse_detail = None;
        self.go(Nav::Browse);
    }

    pub(super) fn browse_clear(&mut self) {
        self.drafts.remove(BROWSE_DRAFT);
        if self.typing.as_deref() == Some(BROWSE_DRAFT) {
            self.field.set("");
        }
        self.browse_detail = None;
        self.browse_searched = false;
        self.browse_error = None;
        self.browse_results = catalog::browse::curated_extra("All");
        self.put_all(&[("browse.kind".into(), Some("All".into())), ("browse.source".into(), Some(SOURCES[0].into()))]);
        self.dirty = true;
    }

    pub(super) fn browse_search(&mut self) {
        if self.browse_busy {
            return;
        }
        let query = self.text_of(BROWSE_DRAFT).trim().to_string();
        let kind = prefs::get(&self.set, "browse.kind").to_string();
        let source = prefs::get(&self.set, "browse.source").to_string();
        self.browse_detail = None;
        self.browse_busy = true;
        self.browse_error = None;
        self.dirty = true;
        self.aside(move || {
            let res = catalog::browse::search(&kind, &source, &query, models::piper_available());
            Box::new(move |a: &mut ControlApp| {
                a.browse_busy = false;
                if a.text_of(BROWSE_DRAFT).trim() != query || prefs::get(&a.set, "browse.kind") != kind || prefs::get(&a.set, "browse.source") != source {
                    a.dirty = true;
                    return;
                }
                a.browse_searched = true;
                match res {
                    Ok(v) => {
                        a.browse_results = v;
                        a.browse_error = None;
                    }
                    Err(e) => {
                        a.browse_error = Some(e);
                    }
                }
                a.dirty = true;
            })
        });
    }

    pub(super) fn get_best(&mut self, kind: &'static str) {
        let best_ids = kind_best(self, kind).to_vec();
        let ids: Vec<String> = kind_list(self, kind).iter().filter(|m| !m.1 && best_ids.contains(&m.0.id)).map(|m| m.0.id.clone()).collect();
        self.get_models(kind, &ids);
    }

    pub(super) fn get_models(&mut self, kind: &'static str, ids: &[String]) {
        if kind == TTS && !models::piper_available() {
            return self.tell("Piper is not installed");
        }
        let all: Vec<Model> = kind_list(self, kind).iter().filter(|m| ids.contains(&m.0.id)).map(|m| m.0.clone()).collect();
        let to = all.iter().map(|m| (m.name.clone(), m.size())).collect();
        self.fetching(
            to,
            all,
            |m, tell| m.fetch(tell),
            |a, got| {
                a.look_at_models();
                a.set = Settings::load();
                for m in &got {
                    match m.kind.as_str() {
                        STT => {
                            let mut ids = models::chosen_for(&a.set, STT_MODELS);
                            models::choose(&mut ids, m, true, &a.stt_models);
                            a.put(STT_MODELS, Some(&ids.join(", ")));
                        }
                        TTS => {
                            let mut ids = models::chosen_for(&a.set, TTS_MODELS);
                            models::choose(&mut ids, m, true, &a.tts_models);
                            a.put(TTS_MODELS, Some(&ids.join(", ")));
                        }
                        _ => {
                            let mut ids = models::chosen(&a.set);
                            models::choose(&mut ids, m, true, &a.models);
                            a.put(CHOSEN, Some(&ids.join(", ")));
                        }
                    }
                }
            },
        );
    }

    pub(super) fn get_remote(&mut self, kind: &str, id: &str) {
        if kind == TTS && !models::piper_available() {
            return self.tell("Piper is not installed");
        }
        let Some(remote) = self.browse_results.iter().find(|r| r.kind == kind && r.id == id).cloned() else { return };
        let what = vec![(remote.name.clone(), remote.size)];
        self.fetching(
            what,
            vec![remote],
            |r, tell| {
                let verify = verify_for_kind(&r.kind);
                catalog::browse::download(r, tell, &verify).map(|_| ())
            },
            |a, got| {
                a.look_at_models();
                a.set = Settings::load();
                for r in got {
                    let key = match r.kind.as_str() {
                        STT => STT_MODELS,
                        TTS => TTS_MODELS,
                        _ => CHOSEN,
                    };
                    let mut ids = models::chosen_for(&a.set, key);
                    if !ids.contains(&r.id) {
                        if r.kind != OCR {
                            ids.clear();
                        }
                        ids.push(r.id);
                    }
                    a.put(key, Some(&ids.join(", ")));
                }
            },
        );
    }

    /// Fetch several, one after the other, and then go on with those that came.
    fn fetching<T: Send + 'static>(
        &mut self,
        what: Vec<(String, u64)>,
        all: Vec<T>,
        get: fn(&T, &mut dyn FnMut(u64) -> bool) -> Result<(), String>,
        then: fn(&mut ControlApp, Vec<T>),
    ) {
        if self.busy.is_some() {
            return self.tell("One thing at a time");
        }
        let stop = Arc::new(AtomicBool::new(false));
        let names = joined(&what.iter().map(|w| w.0.as_str()).collect::<Vec<_>>());
        self.getting = Some(Getting { names, got: 0, size: what.iter().map(|w| w.1).sum(), stop: stop.clone() });
        let (out, wake) = self.teller();
        self.later("Fetching…", move || {
            let (mut done, mut last, mut wrong, mut got) = (0, Instant::now(), None, Vec::new());
            for (t, (_, size)) in all.into_iter().zip(what) {
                let r = get(&t, &mut |n| {
                    if last.elapsed() > Duration::from_millis(100) {
                        last = Instant::now();
                        let n = done + n;
                        let _ = out.send((
                            false,
                            Box::new(move |a: &mut ControlApp| {
                                if let Some(g) = &mut a.getting {
                                    g.got = n;
                                }
                            }),
                        ));
                        wake();
                    }
                    !stop.load(Relaxed)
                });
                if let Err(e) = r {
                    wrong = Some(e);
                    break;
                }
                done += size;
                got.push(t);
            }
            Box::new(move |a: &mut ControlApp| {
                a.getting = None;
                a.check_facts();
                match wrong {
                    Some(e) if e == net::STOPPED => a.tell("Stopped"),
                    Some(e) => a.tell(format!("That did not work: {e}")),
                    None => a.tell("Installed"),
                }
                if !got.is_empty() {
                    then(a, got);
                }
            })
        });
    }

    pub(super) fn halt(&mut self) {
        if let Some(g) = &self.getting {
            g.stop.store(true, Relaxed);
        }
    }

    pub(super) fn use_tool_model(&mut self, kind: &'static str, key: &'static str, id: &str, on: bool) {
        let list = kind_list(self, kind).to_vec();
        let Some(m) = list.iter().find(|m| m.0.id == id).map(|m| m.0.clone()) else { return };
        self.set = Settings::load();
        let mut ids = models::chosen_for(&self.set, key);
        if on && kind != OCR {
            ids.clear();
        }
        models::choose(&mut ids, &m, on, &list);
        self.put(key, Some(&ids.join(", ")));
    }

    pub(super) fn drop_model(&mut self, kind: &str, id: &str) {
        let Some(m) = kind_list(self, kind).iter().find(|m| m.0.id == id).map(|m| m.0.clone()) else { return };
        match m.remove() {
            Ok(()) => {
                let keys: &[&str] = match kind {
                    STT => &[STT_MODELS],
                    TTS => &[TTS_MODELS],
                    _ => &[CHOSEN, OCR_MODELS, CLIPBOARD_MODELS],
                };
                for key in keys {
                    self.set = Settings::load();
                    let mut ids = models::chosen_for(&self.set, key);
                    if ids.iter().any(|i| i == id) {
                        ids.retain(|i| i != id);
                        self.put(key, Some(&ids.join(", ")));
                    }
                }
                self.tell(format!("{} removed", m.name));
            }
            Err(e) => self.tell(format!("It could not be removed: {e}")),
        }
        self.check_facts();
    }

    /// The part of the page for newer versions that is about them.
    pub(super) fn check_models(&mut self) {
        if self.busy.is_some() {
            return self.tell("One thing at a time");
        }
        self.fresh = News::Busy("Asking…");
        let ids = models::chosen(&self.set);
        self.later("Asking…", move || {
            let n = match models::look(&ids) {
                Ok(v) if v.is_empty() => News::Same,
                Ok(v) => News::Newer(v),
                Err(e) => News::Failed(e),
            };
            Box::new(move |a: &mut ControlApp| {
                a.fresh = n;
                a.check_facts();
            })
        });
    }

    pub(super) fn update_models(&mut self) {
        if self.busy.is_some() {
            return self.tell("One thing at a time");
        }
        let News::Newer(v) = std::mem::replace(&mut self.fresh, News::Unasked) else { return };
        let what = v.iter().map(|c| (c.to.name.clone(), c.to.size())).collect();
        self.fetching(
            what,
            v,
            |c, tell| c.make(tell),
            |a, made| {
                a.set = Settings::load();
                if models::put(&mut a.set, &made) {
                    let ids = models::chosen(&a.set).join(", ");
                    a.put(CHOSEN, Some(&ids));
                } else {
                    run::tell("reload");
                }
                a.fresh = News::Done;
            },
        );
    }

    /// Whether there is anything about models to keep new.
    pub(super) fn has_models(&self) -> bool {
        self.on(ON) || self.models.iter().any(|m| m.1)
    }

    /// The row for what could be fetched.
    pub(super) fn changes(v: &[Change]) -> Row {
        let names = joined(&v.iter().map(|c| c.to.name.as_str()).collect::<Vec<_>>());
        let size = files::size(v.iter().map(|c| c.to.size()).sum());
        let gone = v.iter().any(|c| c.from.is_some());
        Row::line(
            Glyph::Download,
            format!("{names} can be better"),
            format!("Fetches {size}{}. Files are read again with it, little by little", if gone { ", in place of the one you have" } else { "" }),
        )
        .button("Update", Do::UpdateModels)
    }

    /// Progress row reused by the Updates page while fetching.
    pub(super) fn progress(&self) -> Option<Row> {
        self.download_row()
    }
}
