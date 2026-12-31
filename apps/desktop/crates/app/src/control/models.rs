//! Local machine learning models in the settings window:
//! - Models → OCR page: Downloaded (at top), Recommended (no redundant tag),
//!   Browse (multi-source search across Hugging Face & ModelScope), and Updates.
//! - Reusable per-tool downloaded-model selector for Files, OCR tool, Clipboard.

use super::parts::{Below, Control, Do, Group, Nav, Row};
use super::{ControlApp, News};
use crate::item::Icon;
use crate::models::{self, CHOSEN, CLIPBOARD_MODELS, OCR_MODELS, ON};
use crate::prefs;
use crate::run;
use crate::ui::glyphs::Glyph;
use engine::models::{self as catalog, Change, Model, OCR, SOURCES};
use engine::settings::Settings;
use engine::{dirs, files, folders, net};
use paint::canvas::Color;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

const NONE: &str = "Nothing can be read with OCR without a downloaded model";
const BROWSE_DRAFT: &str = "models.browse";

/// What is fetched right now.
pub struct Getting {
    names: String,
    got: u64,
    size: u64,
    stop: Arc<AtomicBool>,
}

/// "one, two and three"
fn joined(v: &[&str]) -> String {
    match v {
        [all @ .., last] if !all.is_empty() => format!("{} and {last}", all.join(", ")),
        v => v.concat(),
    }
}

impl ControlApp {
    /// Look at which models are installed locally.
    pub(super) fn look_at_models(&mut self) {
        self.models = catalog::all(OCR)
            .into_iter()
            .map(|m| {
                let here = m.is_here();
                (m, here)
            })
            .collect();
        self.best = catalog::best(OCR);
    }

    /// Whether a model is installed and enabled for `key`.
    fn is_used_for(&self, key: &str, id: &str) -> bool {
        self.models.iter().any(|m| m.1 && m.0.id == id) && models::chosen_for(&self.set, key).iter().any(|c| c == id)
    }

    /// The dedicated **Models → OCR** settings page.
    ///
    /// Order:
    /// 1. **Downloaded** — every installed model on top for clean management.
    /// 2. **Recommended** — curated compatible models (no redundant "Recommended" tag).
    /// 3. **Updates and storage** — browse shortcut, update checks, auto-update, folder.
    pub(crate) fn models_page(&self) -> Vec<Group> {
        let mut groups = Vec::new();

        // 1. Downloaded models on top.
        let mut downloaded_rows = Vec::new();
        if let Some(row) = self.download_row() {
            downloaded_rows.push(row);
        }
        let installed: Vec<&Model> = self.models.iter().filter(|(_, here)| *here).map(|(m, _)| m).collect();
        if installed.is_empty() {
            let best: Vec<&Model> = self.models.iter().filter(|m| !m.1 && self.best.contains(&m.0.id)).map(|m| &m.0).collect();
            let mut r = Row::line(Glyph::Scan, "No OCR models downloaded yet", "Download a recommended model below or browse more compatible models");
            if !best.is_empty() && self.getting.is_none() {
                let names = joined(&best.iter().map(|m| m.name.as_str()).collect::<Vec<_>>());
                let total: u64 = best.iter().map(|m| m.size()).sum();
                r = r.button(format!("Get {names}, {}", files::size(total)), Do::GetBest);
            }
            downloaded_rows.push(r);
        } else {
            for m in &installed {
                let size = m.size();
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
                let drop = Do::DropModel(m.id.clone());
                let remove = if m.is_known() || m.is_browsed() {
                    drop
                } else {
                    Do::Ask(format!("Put the model “{}” into the trash?", m.name), "Remove", Box::new(drop))
                };
                let mut r = Row::new(&m.name, parts.join(" · "), Control::Value("Downloaded".into())).small(Glyph::Trash, remove);
                r.icon = Some(Icon::Line(Glyph::Scan, Color(0xc8f0f2f6)));
                downloaded_rows.push(r);
            }
        }
        groups.push(Group { title: "Downloaded".into(), rows: downloaded_rows });

        // 2. Recommended models (curated list, no redundant "Recommended" tag on rows).
        let mut recommended_rows = Vec::new();
        for (m, here) in &self.models {
            if !m.is_known() || *here {
                continue;
            }
            let note = format!("{}. {}", files::size(m.size()), m.about);
            let r = Row::new(&m.name, note, Control::None).button("Download", Do::GetModel(m.id.clone()));
            recommended_rows.push(r);
        }
        if !recommended_rows.is_empty() {
            groups.push(Group { title: "Recommended".into(), rows: recommended_rows });
        }

        // 3. More models, updates & folder shortcut.
        let mut extra = Vec::new();
        extra.push(
            Row::line(Glyph::Globe, "Browse more models", "Search Hugging Face and ModelScope for Zeph-compatible OCR models")
                .button("Browse", Do::Go(Nav::Browse)),
        );
        let check_row = match &self.fresh {
            News::Unasked => Row::line(Glyph::Download, "Model updates", "Check whether newer versions of your recommended models are available").button("Check", Do::CheckModels),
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
        extra.push(check_row);
        if let Some(p) = prefs::pref(models::AUTO) {
            let mut r = self.row_of(p);
            r.icon = Some(Icon::Line(Glyph::Restart, Color(0xc8f0f2f6)));
            extra.push(r);
        }
        let ocr_dir = dirs::text(&folders::now(folders::OCR));
        extra.push(Row::line(Glyph::Folder, "Models folder", dirs::short(&ocr_dir)).button("Open", Do::Open(ocr_dir)));
        groups.push(Group { title: "More models and updates".into(), rows: extra });

        groups
    }

    /// Dedicated **Models → Browse** settings page for discovering and
    /// installing verified Zeph-compatible models across registries.
    pub(crate) fn browse_page(&self) -> Vec<Group> {
        let mut groups = Vec::new();

        if let Some(row) = self.download_row() {
            groups.push(Group { title: "Downloading".into(), rows: vec![row] });
        }

        // 1. Clean segmented Source picker + instant search bar.
        let mut filter_rows = Vec::new();
        filter_rows.push(Row::new(
            "Model type",
            "Only models compatible with Zeph's built-in runtime are shown and verified before installing",
            Control::Value("OCR".into()),
        ));
        if let Some(p) = prefs::pref("browse.source") {
            filter_rows.push(self.row_of(p));
        }
        let query_raw = self.text_of(BROWSE_DRAFT);
        let search_btn = if self.browse_busy { "Searching…" } else { "Search" };
        let mut search_row = Row::new(
            "Search",
            "Filter immediately as you type, or press Enter / click Search to query registries live",
            Control::Text(BROWSE_DRAFT.into(), "e.g. latin, korean, russian, arabic…"),
        )
        .button(search_btn, Do::BrowseSearch);
        if !query_raw.trim().is_empty() || self.browse_searched {
            search_row = search_row.button("Reset", Do::BrowseClear);
        }
        if let Some(err) = &self.browse_error {
            search_row.warn = err.clone();
        }
        filter_rows.push(search_row);
        groups.push(Group { title: "Find models".into(), rows: filter_rows });

        // 2. Results list (filtered by chosen source and query).
        let source_name = prefs::get(&self.set, "browse.source");
        let query = query_raw.trim().to_lowercase();
        let mut result_rows = Vec::new();
        for rm in &self.browse_results {
            if source_name != SOURCES[0] && rm.source != source_name {
                continue;
            }
            if !query.is_empty() {
                let hay = format!("{} {} {} {}", rm.name, rm.about, rm.repo, rm.source).to_lowercase();
                if !query.split_whitespace().all(|w| hay.contains(w)) {
                    continue;
                }
            }
            let here = self.models.iter().any(|(m, h)| *h && m.id == rm.id) || rm.is_here();
            let note = format!("{} · {}", rm.source, rm.about);
            let mut r = if here {
                Row::new(&rm.name, note, Control::Value("Downloaded".into())).small(Glyph::Trash, Do::DropModel(rm.id.clone()))
            } else {
                Row::new(&rm.name, note, Control::None).button("Download", Do::GetRemote(rm.id.clone()))
            };
            if rm.verified {
                r.tag = "Verified";
            }
            result_rows.push(r);
            if result_rows.len() >= 30 {
                break;
            }
        }
        let count = result_rows.len();
        if result_rows.is_empty() {
            let msg = if self.browse_busy {
                Row::new("Searching registries…", "Looking for Zeph-compatible PP-OCR ONNX models", Control::None)
            } else {
                Row::new("No matching compatible models", "Try a broader keyword, switch source above, or click Search to query online", Control::None)
                    .button("Search online", Do::BrowseSearch)
            };
            result_rows.push(msg);
        }
        let heading = if self.browse_searched {
            format!("Compatible models · {count}")
        } else {
            format!("Popular compatible models · {count}")
        };
        groups.push(Group { title: heading, rows: result_rows });

        groups
    }

    /// Rows for picking which already-downloaded OCR models a tool uses,
    /// designed to sit cleanly inside a tool's OCR/Models section.
    pub(crate) fn tool_model_rows(&self, key: &'static str) -> Vec<Row> {
        let installed: Vec<&Model> = self.models.iter().filter(|(_, here)| *here).map(|(m, _)| m).collect();
        let mut rows = Vec::new();
        if installed.is_empty() {
            let mut r = Row::new("No OCR models downloaded", "Download OCR models in the Models section first", Control::None)
                .button("Manage models", Do::Go(Nav::Models));
            r.warn = NONE.into();
            rows.push(r);
            return rows;
        }
        let any_used = installed.iter().any(|m| self.is_used_for(key, &m.id));
        let mut idle = !any_used && key == CHOSEN;
        for m in &installed {
            let used = self.is_used_for(key, &m.id);
            let note = if m.size() > 0 {
                format!("Model · {} · {}", files::size(m.size()), m.about)
            } else if !m.about.is_empty() {
                format!("Model · {}", m.about)
            } else {
                "Model".into()
            };
            let mut r = Row::new(&m.name, note, Control::Turn(Do::UseToolModel(key, m.id.clone(), !used), used));
            if std::mem::take(&mut idle) {
                r.warn = NONE.into();
            }
            rows.push(r);
        }
        rows.push(Row::new("More models", "Download, browse or remove OCR models", Control::None).button("Manage models", Do::Go(Nav::Models)));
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

    pub(super) fn browse_clear(&mut self) {
        self.drafts.remove(BROWSE_DRAFT);
        if self.typing.as_deref() == Some(BROWSE_DRAFT) {
            self.field.set("");
        }
        self.browse_searched = false;
        self.browse_error = None;
        self.browse_results = catalog::browse::curated_extra(OCR);
        self.dirty = true;
    }

    pub(super) fn browse_search(&mut self) {
        if self.browse_busy {
            return;
        }
        let query = self.text_of(BROWSE_DRAFT).trim().to_string();
        let source = prefs::get(&self.set, "browse.source").to_string();
        self.browse_busy = true;
        self.browse_error = None;
        self.dirty = true;
        self.aside(move || {
            let res = catalog::browse::search(OCR, &source, &query);
            Box::new(move |a: &mut ControlApp| {
                a.browse_busy = false;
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

    pub(super) fn get_best(&mut self) {
        let ids: Vec<String> = self.models.iter().filter(|m| !m.1 && self.best.contains(&m.0.id)).map(|m| m.0.id.clone()).collect();
        self.get_models(&ids);
    }

    pub(super) fn get_models(&mut self, ids: &[String]) {
        let all: Vec<Model> = self.models.iter().filter(|m| ids.contains(&m.0.id)).map(|m| m.0.clone()).collect();
        let to = all.iter().map(|m| (m.name.clone(), m.size())).collect();
        self.fetching(to, all, |m, tell| m.fetch(tell), |a, got| {
            a.set = Settings::load();
            let mut ids = models::chosen(&a.set);
            got.iter().for_each(|m| models::choose(&mut ids, m, true, &a.models));
            a.put(CHOSEN, Some(&ids.join(", ")));
        });
    }

    pub(super) fn get_remote(&mut self, id: &str) {
        let Some(remote) = self.browse_results.iter().find(|r| r.id == id).cloned() else { return };
        let what = vec![(remote.name.clone(), 0)];
        self.fetching(
            what,
            vec![remote],
            |r, tell| catalog::browse::download(r, tell, &ml::verify_ocr_dir).map(|_| ()),
            |a, got| {
                a.look_at_models();
                a.set = Settings::load();
                let mut ids = models::chosen(&a.set);
                for r in got {
                    if !ids.contains(&r.id) {
                        ids.push(r.id);
                    }
                }
                a.put(CHOSEN, Some(&ids.join(", ")));
            },
        );
    }

    /// Fetch several, one after the other, and then go on with those that came.
    fn fetching<T: Send + 'static>(&mut self, what: Vec<(String, u64)>, all: Vec<T>, get: fn(&T, &mut dyn FnMut(u64) -> bool) -> Result<(), String>, then: fn(&mut ControlApp, Vec<T>)) {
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
                        let _ = out.send((false, Box::new(move |a: &mut ControlApp| {
                            if let Some(g) = &mut a.getting {
                                g.got = n;
                            }
                        })));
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
                    None => a.tell("It is here"),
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

    pub(super) fn use_tool_model(&mut self, key: &'static str, id: &str, on: bool) {
        let Some(m) = self.models.iter().find(|m| m.0.id == id).map(|m| m.0.clone()) else { return };
        self.set = Settings::load();
        let mut ids = models::chosen_for(&self.set, key);
        models::choose(&mut ids, &m, on, &self.models);
        self.put(key, Some(&ids.join(", ")));
    }

    pub(super) fn drop_model(&mut self, id: &str) {
        let Some(m) = self.models.iter().find(|m| m.0.id == id).map(|m| m.0.clone()) else { return };
        match m.remove() {
            Ok(()) => {
                // Remove from every tool's model selection list.
                for key in [CHOSEN, OCR_MODELS, CLIPBOARD_MODELS] {
                    self.set = Settings::load();
                    let mut ids = models::chosen_for(&self.set, key);
                    if ids.iter().any(|i| i == id) {
                        ids.retain(|i| i != id);
                        self.put(key, Some(&ids.join(", ")));
                    }
                }
                self.tell(format!("{} is gone", m.name));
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
        self.fetching(what, v, |c, tell| c.make(tell), |a, made| {
            a.set = Settings::load();
            if models::put(&mut a.set, &made) {
                let ids = models::chosen(&a.set).join(", ");
                a.put(CHOSEN, Some(&ids));
            } else {
                run::tell("reload");
            }
            a.fresh = News::Done;
        });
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
