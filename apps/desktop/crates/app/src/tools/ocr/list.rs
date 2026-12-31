//! Picker list for the OCR tool when no image is currently open on the canvas.

use super::acts::{OcrAct, expand_path};
use crate::item::{Act, Icon, What, action};
use crate::launcher::App;
use crate::launcher::rows::{List, row};
use crate::ui::glyphs::Glyph;
use engine::clips::Kind as ClipKind;
use engine::dirs;
use paint::canvas::Color;
use std::path::Path;

fn is_ocr_file(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "jpe" | "jfif" | "webp" | "gif" | "bmp"
            | "pdf"
            | "mp4" | "m4v" | "mov" | "mkv"
            | "docx" | "docm" | "pptx" | "pptm" | "ppsx" | "xlsx" | "xlsm" | "odt" | "odp" | "ods" | "epub"
    )
}

pub fn rows(a: &App, q: &str) -> List {
    let mut rows = Vec::new();
    let mut heads = Vec::new();
    let q_trim = q.trim();
    let ql = q_trim.to_lowercase();

    // If the user typed or pasted a valid file path directly, offer it first.
    if !q_trim.is_empty() {
        let expanded = expand_path(q_trim);
        if Path::new(&expanded).is_file() {
            let name = dirs::name(&expanded).to_string();
            let acts = vec![action(Glyph::Scan, "Read text with OCR", "Enter", Act::Ocr(OcrAct::File(expanded.clone())))];
            rows.push(row(
                format!("ocr:path:{expanded}"),
                Icon::File(expanded.clone(), vec!["image-x-generic".into()]),
                format!("Read {name}"),
                dirs::short(&expanded),
                What::Idea(acts),
            ));
        }
    }

    // Core OCR actions: Capture & crop screen, Paste from clipboard.
    let show_capture = ql.is_empty() || "capture screen crop screenshot state".contains(&ql);
    let show_paste = ql.is_empty() || "paste clipboard image file".contains(&ql);
    if show_capture || show_paste {
        heads.push((rows.len(), "Start with".into()));
    }
    if show_capture {
        let acts = vec![action(Glyph::Crop, "Capture & crop screen", "Enter", Act::Ocr(OcrAct::Capture))];
        rows.push(row(
            "ocr:capture",
            Icon::Line(Glyph::Crop, Color::rgb(0x34d399)),
            "Capture & crop screen",
            "Capture the current screen, drag to crop, and select text directly on it",
            What::Idea(acts),
        ));
    }
    if show_paste {
        let acts = vec![action(Glyph::Clipboard, "Read from clipboard", "Enter", Act::Ocr(OcrAct::Paste))];
        rows.push(row(
            "ocr:paste",
            Icon::Line(Glyph::Clipboard, Color::rgb(0xf5a623)),
            "Paste image or file",
            "Read the image or file currently on your clipboard (Ctrl+V)",
            What::Idea(acts),
        ));
    }

    // Recent clipboard images.
    let mut clip_started = false;
    for c in a.tools.clipboard.clips.list.iter().filter(|c| c.kind == ClipKind::Image).take(6) {
        let path = a.tools.clipboard.clips.path(c).to_string_lossy().into_owned();
        if !Path::new(&path).is_file() {
            continue;
        }
        let note = if !c.ocr.is_empty() {
            c.ocr.lines().next().unwrap_or("").chars().take(80).collect::<String>()
        } else {
            "Copied image".into()
        };
        if !ql.is_empty() && !note.to_lowercase().contains(&ql) && !"clipboard image picture".contains(&ql) {
            continue;
        }
        if !clip_started {
            heads.push((rows.len(), "Copied images".into()));
            clip_started = true;
        }
        let acts = vec![action(Glyph::Scan, "Read text with OCR", "Enter", Act::Ocr(OcrAct::File(path.clone())))];
        rows.push(row(
            format!("ocr:clip:{}", c.id),
            Icon::File(path, vec!["image-x-generic".into()]),
            "Clipboard image",
            note,
            What::Idea(acts),
        ));
    }

    // Recent OCR-able files from Files.
    let mut files_started = false;
    for (item, _) in &a.tools.files.recent {
        if item.dir || !is_ocr_file(&item.path) {
            continue;
        }
        if !ql.is_empty() && !item.name.to_lowercase().contains(&ql) && !item.path.to_lowercase().contains(&ql) {
            continue;
        }
        if !files_started {
            heads.push((rows.len(), "Recent files".into()));
            files_started = true;
        }
        let acts = vec![action(Glyph::Scan, "Read text with OCR", "Enter", Act::Ocr(OcrAct::File(item.path.clone())))];
        rows.push(row(
            format!("ocr:file:{}", item.path),
            Icon::File(item.path.clone(), vec!["image-x-generic".into()]),
            item.name.clone(),
            item.place(),
            What::Idea(acts),
        ));
        if rows.len() >= 24 {
            break;
        }
    }

    // Offer shortcut to Models settings if no OCR models are downloaded yet.
    if engine::models::downloaded(engine::models::OCR).is_empty() {
        heads.push((rows.len(), "Setup".into()));
        let acts = vec![action(Glyph::Download, "Download OCR models", "Enter", Act::Settings("models".into()))];
        rows.push(row(
            "ocr:models",
            Icon::Line(Glyph::Download, Color::rgb(0x5aa9ff)),
            "Download OCR models",
            "Get recommended models or browse Hugging Face in Settings → Models → OCR",
            What::Idea(acts),
        ));
    }

    (rows, heads)
}
