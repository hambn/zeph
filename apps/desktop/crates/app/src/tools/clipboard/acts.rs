//! What a key or a click does.

use crate::item::{Act, Mode};
use crate::launcher::App;
use crate::launcher::act;
use crate::load;
use crate::models::{self, CLIPBOARD_MODELS};
use crate::run::worker;
use crate::tools::files::eyes::VideoOcr;
use crate::work::{Done, Lane};
use engine::clips::Kind;
use host::{Clip, Host};
use std::sync::Arc;

/// Largest copied file (25 MB) to auto-OCR in the background for Clipboard.
const MAX_CLIP_FILE: u64 = 25 * 1024 * 1024;

/// What only the clipboard does, by the id of what was copied.
#[derive(Clone, Debug)]
pub enum ClipAct {
    Copy(u64),
    Delete(u64),
    Pin(u64),
    /// Delete all but the pinned.
    Clear,
}

pub fn run(a: &mut App, act: ClipAct, host: &mut dyn Host) {
    match act {
        ClipAct::Copy(id) => copy(a, host, id),
        ClipAct::Delete(id) => delete(a, id),
        ClipAct::Pin(id) => pin(a, id),
        ClipAct::Clear => clear(a),
    }
}

/// Copy something again, as what it was.
fn copy(a: &mut App, host: &mut dyn Host, id: u64) {
    let Some(c) = a.tools.clipboard.clips.get(id).cloned() else { return };
    let clip = match c.kind {
        Kind::Files => Clip::Files(c.text.lines().map(String::from).collect()),
        Kind::Image => match std::fs::read(a.tools.clipboard.clips.path(&c)) {
            Ok(d) => {
                let kind = if d.starts_with(b"\xff\xd8") { "image/jpeg" } else { "image/png" };
                Clip::Image(Arc::new(d), kind.into())
            }
            Err(e) => return a.tell(format!("The picture is gone: {e}")),
        },
        _ => Clip::Text(a.tools.clipboard.clips.full(&c)),
    };
    act::run(a, Act::Copy(clip), host);
}

/// Forget one.
fn delete(a: &mut App, id: u64) {
    a.tools.clipboard.clips.remove(id);
    a.tools.clipboard.clips.save();
    let at = a.list.sel;
    a.rebuild(true);
    a.select(at.min(a.list.rows.len().max(1) - 1));
}

/// Keep it at the top, or no longer.
fn pin(a: &mut App, id: u64) {
    let on = a.tools.clipboard.clips.pin(id);
    a.tools.clipboard.clips.save();
    a.rebuild(true);
    a.tell(if on { "Pinned" } else { "Unpinned" });
}

/// All but the pinned.
fn clear(a: &mut App) {
    a.tools.clipboard.clips.clear();
    a.tools.clipboard.clips.save();
    a.rebuild(false);
}

/// Run background OCR on one copied image or file clip so its text is searchable.
pub fn ocr_clip(a: &mut App, id: u64) {
    if !a.tools.clipboard.ocr || !a.tools.clipboard.attempted.insert(id) {
        return;
    }
    let Some(c) = a.tools.clipboard.clips.get(id).cloned() else { return };
    if !c.ocr.is_empty() || !matches!(c.kind, Kind::Image | Kind::Files) {
        return;
    }
    let folders = models::folders_for(&a.world.set, CLIPBOARD_MODELS);
    if folders.is_empty() {
        return;
    }
    let image_path = (c.kind == Kind::Image).then(|| a.tools.clipboard.clips.path(&c));
    let files: Vec<String> = if c.kind == Kind::Files {
        c.text.lines().take(5).map(String::from).collect()
    } else {
        Vec::new()
    };
    let ticket=worker::ocr_ticket();
    a.kit.work.run(Lane::Slow, load::billed_to(Mode::Clipboard, move || {
        sys::lower_priority();
        let text = if let Some(path) = image_path {
            worker::ocr_image_file(ticket, &path, &folders).unwrap_or_default()
        } else {
            let mut joined = Vec::new();
            for p in &files {
                if !is_ocr_file(p) {
                    continue;
                }
                if std::fs::metadata(p).is_ok_and(|m| m.len() > MAX_CLIP_FILE) {
                    continue;
                }
                if let Ok(t) = worker::ocr_file_text(ticket, p, &folders, VideoOcr::Off) {
                    let t = t.trim();
                    if !t.is_empty() {
                        joined.push(t.to_string());
                    }
                }
            }
            joined.join("\n")
        };
        Some(Box::new(move |a: &mut App| {
            if !ticket.current() || !a.tools.clipboard.ocr {a.tools.clipboard.attempted.remove(&id);return;}
            if !text.trim().is_empty() {
                a.tools.clipboard.clips.set_ocr(id, text);
                if a.mode == Mode::Clipboard {
                    a.rebuild(true);
                }
            }
            if a.mode == Mode::Clipboard {
                backfill_ocr(a);
            }
            // Release cached OCR weights and trim heap once the launcher is idle/closed.
            a.gives_back = true;
        }) as Done)
    }));
}

/// Lazily OCR the newest unindexed copied image/file clip when the launcher opens.
pub fn backfill_ocr(a: &mut App) {
    if !a.tools.clipboard.ocr || models::folders_for(&a.world.set, CLIPBOARD_MODELS).is_empty() {
        return;
    }
    let next = a
        .tools
        .clipboard
        .clips
        .list
        .iter()
        .take(20)
        .find(|c| matches!(c.kind, Kind::Image | Kind::Files) && c.ocr.is_empty() && !a.tools.clipboard.attempted.contains(&c.id))
        .map(|c| c.id);
    if let Some(id) = next {
        ocr_clip(a, id);
    }
}

fn is_ocr_file(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "jpe" | "jfif" | "webp" | "gif" | "bmp"
            | "pdf"
            | "docx" | "docm" | "pptx" | "pptm" | "ppsx" | "xlsx" | "xlsm" | "odt" | "odp" | "ods" | "epub"
    )
}
