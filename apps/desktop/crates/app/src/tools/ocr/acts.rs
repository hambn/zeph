//! Actions for the OCR tool: screen capture & crop, paste, file reading,
//! interactive text selection, and quick actions on recognized text.

use crate::desk;
use crate::item::{Act, Mode};
use crate::launcher::{App, act};
use crate::load;
use crate::models::{self, OCR_MODELS};
use crate::prefs;
use crate::run::worker;
use crate::tools::files::eyes::{self, VideoOcr};
use crate::work::{Done, Lane};
use engine::dirs;
use engine::files::Sight;
use host::system::Capture;
use host::{Clip, Host};
use paint::Picture;
use std::path::Path;
use std::rc::Rc;

/// Actions specific to the OCR tool.
#[derive(Clone, Debug)]
pub enum OcrAct {
    Speak,
    SwitchView,
    /// Hide the launcher, capture the current screen, and open in crop mode.
    Capture,
    /// Read an image or file from the current clipboard.
    Paste,
    /// Open and read a file (image, PDF, video, Word/PowerPoint/Excel/EPUB).
    File(String),
    /// Enter crop mode on the current source image.
    StartCrop,
    /// Exit crop mode and run OCR on the full source image.
    ReadFull,
    /// Toggle/select one detected text line by index.
    ToggleLine(usize),
    /// Select all detected text lines.
    SelectAll,
    /// Clear selected lines (or return to picker if none selected).
    Clear,
    /// Copy selected (or all) recognized text.
    Copy,
    /// Open selected (or all) text in Translate.
    Translate,
    /// Look up selected (or all) text in Dictionary.
    Define,
    /// Search selected (or all) text on the web.
    WebSearch,
    /// Save selected (or all) text to Library.
    SaveLibrary,
}

pub fn run(a: &mut App, what: OcrAct, host: &mut dyn Host) {
    match what {
        OcrAct::SwitchView => {a.tools.ocr.original=!a.tools.ocr.original;a.tools.ocr.selected.clear();a.tools.ocr.doc.selection=0..0;a.dirty=true;}
        OcrAct::Speak => {
            let text=a.tools.ocr.active_text();
            let lang=crate::tools::translate::source(None,&text);
            act::run(a,Act::Speak(if lang.is_empty(){"en"}else{lang},text),host);
        }
        OcrAct::Capture => capture(a),
        OcrAct::Paste => paste(a),
        OcrAct::File(path) => open_file(a, path),
        OcrAct::StartCrop => {
            if a.tools.ocr.source.is_some() {
                a.tools.ocr.cropping = true;
                a.tools.ocr.drag_from = None;
                a.tools.ocr.drag_to = None;
                a.tools.ocr.selected.clear();
                a.dirty = true;
            }
        }
        OcrAct::ReadFull => {
            if let Some(src) = a.tools.ocr.source.clone() {
                a.tools.ocr.cropping = false;
                a.tools.ocr.drag_from = None;
                a.tools.ocr.drag_to = None;
                a.tools.ocr.image = Some(src.clone());
                run_ocr_on_picture(a, (*src).clone());
            }
        }
        OcrAct::ToggleLine(i) => {
            let additive = a.mods.ctrl || a.mods.shift;
            a.tools.ocr.toggle_line(i, additive);
            a.dirty = true;
        }
        OcrAct::SelectAll => {
            a.tools.ocr.select_all();
            a.dirty = true;
        }
        OcrAct::Clear => {
            worker::stop_ocr();
            a.tools.ocr.clear();
            a.rebuild(true);
            a.dirty = true;
        }
        OcrAct::Copy => {
            let text = a.tools.ocr.active_text();
            if text.is_empty() {
                a.tell("No text to copy");
            } else {
                act::run(a, Act::CopyStay(text), host);
            }
        }
        OcrAct::Translate => {
            let text = a.tools.ocr.active_text();
            if text.is_empty() {
                a.tell("No text to translate");
            } else {
                a.show_text(Mode::Translate, &text.replace('\n', " "));
            }
        }
        OcrAct::Define => {
            let text = a.tools.ocr.active_text();
            let word = text.split_whitespace().next().unwrap_or("").trim_matches(|c: char| !c.is_alphanumeric());
            if word.is_empty() {
                a.tell("No word to look up");
            } else {
                a.show_text(Mode::Dictionary, word);
            }
        }
        OcrAct::WebSearch => {
            let text = a.tools.ocr.active_text();
            if text.is_empty() {
                a.tell("No text to search");
            } else {
                a.show_text(Mode::Web, &text.replace('\n', " "));
            }
        }
        OcrAct::SaveLibrary => {
            let text = a.tools.ocr.active_text();
            if text.is_empty() {
                a.tell("No text to save");
            } else {
                act::run(a, Act::Name(text), host);
            }
        }
    }
}

/// Hide the launcher, capture the current desktop screen, and reopen OCR in crop mode.
pub fn capture(a: &mut App) {
    a.want_hide = true;
    a.kit.work.run(Lane::Slow, || {
        // Give the launcher time to disappear before capturing the screen.
        std::thread::sleep(std::time::Duration::from_millis(140));
        let res = desk::system().capture_screen();
        Some(Box::new(move |a: &mut App| match res {
            Ok(Some(cap)) => {
                let pic = match cap {
                    Capture::Encoded(bytes) => Picture::decode(&bytes, 2400),
                    Capture::Pixels(w, h, px) => Some(Picture { w, h, px }),
                };
                match pic {
                    Some(p) => {
                        let rc = Rc::new(p);
                        a.tools.ocr.clear();
                        a.tools.ocr.source = Some(rc.clone());
                        a.tools.ocr.image = Some(rc);
                        a.tools.ocr.label = "Screen capture".into();
                        a.tools.ocr.cropping = true;
                        a.want_show = Some((Mode::Ocr, String::new(), Some("Drag to crop an area, or press Enter for the full screen".into())));
                    }
                    None => {
                        a.want_show = Some((Mode::Ocr, String::new(), Some("Captured screen could not be decoded".into())));
                    }
                }
            }
            Ok(None) => {
                a.want_show = Some((Mode::Ocr, String::new(), None));
            }
            Err(e) => {
                a.want_show = Some((Mode::Ocr, String::new(), Some(format!("Screen capture failed: {e}"))));
            }
        }) as Done)
    });
}

/// Read whatever image or file is currently on the clipboard.
pub fn paste(a: &mut App) {
    let clip = a.world.clip.clone().or_else(|| {
        // Large clipboard images are evicted from RAM while idle; reload the
        // newest saved image/file from disk if available.
        let latest = a.tools.clipboard.clips.list.first()?;
        match latest.kind {
            engine::clips::Kind::Image => std::fs::read(a.tools.clipboard.clips.path(latest))
                .ok()
                .map(|d| Clip::Image(std::sync::Arc::new(d), "image/png".into())),
            engine::clips::Kind::Files => Some(Clip::Files(latest.text.lines().map(String::from).collect())),
            _ => None,
        }
    });
    match clip {
        Some(Clip::Image(bytes, _)) => {
            if let Some(p) = Picture::decode(&bytes, 2400) {
                load_picture(a, p, "Clipboard image".into());
            } else {
                a.tell("Could not decode the copied image");
            }
        }
        Some(Clip::Files(paths)) => {
            if let Some(first) = paths.into_iter().next() {
                open_file(a, first);
            } else {
                a.tell("Clipboard has no files");
            }
        }
        Some(Clip::Text(text)) => {
            let trimmed = text.trim();
            let expanded = expand_path(trimmed);
            if Path::new(&expanded).is_file() {
                open_file(a, expanded);
            } else {
                a.tell("Clipboard has text, not an image or file path");
            }
        }
        None => a.tell("Clipboard is empty"),
    }
}

pub fn expand_path(s: &str) -> String {
    let s = s.trim().trim_matches('"').trim_matches('\'');
    if let Some(rest) = s.strip_prefix("~/") {
        dirs::home().join(rest).to_string_lossy().into_owned()
    } else {
        s.to_string()
    }
}

/// Load a decoded `Picture` into the OCR tool and immediately run OCR on it.
pub fn load_picture(a: &mut App, p: Picture, label: String) {
    if a.mode != Mode::Ocr {
        a.enter(Mode::Ocr);
    }
    let rc = Rc::new(p.clone());
    a.tools.ocr.clear();
    a.tools.ocr.source = Some(rc.clone());
    a.tools.ocr.image = Some(rc);
    a.tools.ocr.label = label;
    run_ocr_on_picture(a, p);
}

/// Open a file (picture, PDF, video, Word/PowerPoint/Excel/LibreOffice/EPUB) in the OCR tool.
pub fn open_file(a: &mut App, path: String) {
    let path = expand_path(&path);
    if !Path::new(&path).is_file() {
        a.tell("File not found");
        return;
    }
    if a.mode != Mode::Ocr {
        a.enter(Mode::Ocr);
    }
    let folders = models::folders_for(&a.world.set, OCR_MODELS);
    if folders.is_empty() {
        a.tools.ocr.clear();
        a.tools.ocr.label = dirs::name(&path).to_string();
        a.tools.ocr.error = Some("No OCR models downloaded yet. Download one in Settings → Models → OCR.".into());
        a.dirty = true;
        return;
    }

    let label = dirs::name(&path).to_string();
    let sight = Sight::of(&path);
    let video_mode = VideoOcr::from_pref(prefs::get(&a.world.set, "files.video_ocr"));

    a.tools.ocr.clear();
    a.tools.ocr.label = label;
    a.tools.ocr.busy = true;
    let job = a.tools.ocr.job;
    a.dirty = true;

    let ticket=worker::ocr_ticket();
    a.kit.work.run(Lane::Slow, load::billed_to(Mode::Ocr, move || {
        if !ticket.current(){return None;}
        let pic = eyes::load_picture(&path);
        let result = match (&pic, sight) {
            (Some(p), Sight::Picture) => worker::ocr_picture(ticket, p, &folders).map(|lines| (lines, String::new())),
            (Some(p), _) => {
                // For PDF/video/documents: get interactive boxes for the preview page/frame
                // AND full text across all pages/frames/embedded images.
                let lines = worker::ocr_picture(ticket, p, &folders).unwrap_or_default();
                worker::ocr_file_text(ticket, &path,&folders,video_mode).map(|full|(lines,full))
            }
            (None, _) => worker::ocr_file_text(ticket, &path, &folders, video_mode).map(|full| (Vec::new(), full)),
        };
        Some(Box::new(move |a: &mut App| {
            if a.tools.ocr.job != job {
                return;
            }
            a.tools.ocr.busy = false;
            if let Some(p) = pic {
                let rc = Rc::new(p);
                a.tools.ocr.source = Some(rc.clone());
                a.tools.ocr.image = Some(rc);
            }
            match result {
                Ok((lines, full)) => {
                    a.tools.ocr.lines = lines;
                    a.tools.ocr.full_text = full;
                    a.tools.ocr.error = None;
                    a.tools.ocr.update_document();
                    if a.tools.ocr.lines.is_empty() && a.tools.ocr.full_text.trim().is_empty() {
                        a.tell("No text found");
                    }
                }
                Err(e) => {
                    a.tools.ocr.error = Some(e);
                }
            }
            a.dirty = true;
        }) as Done)
    }));
}

/// Run OCR asynchronously on an already-decoded `Picture` (used for crops,
/// full-screen reads, and pasted clipboard images).
pub fn run_ocr_on_picture(a: &mut App, pic: Picture) {
    let folders = models::folders_for(&a.world.set, OCR_MODELS);
    if folders.is_empty() {
        a.tools.ocr.busy = false;
        a.tools.ocr.error = Some("No OCR models downloaded yet. Download one in Settings → Models → OCR.".into());
        a.dirty = true;
        return;
    }
    a.tools.ocr.busy = true;
    a.tools.ocr.error = None;
    a.tools.ocr.lines.clear();
    a.tools.ocr.selected.clear();
    a.tools.ocr.full_text.clear();
    a.tools.ocr.doc=Default::default();
    a.tools.ocr.job = a.tools.ocr.job.wrapping_add(1);
    let job = a.tools.ocr.job;
    a.dirty = true;

    let ticket=worker::ocr_ticket();
    a.kit.work.run(Lane::Slow, load::billed_to(Mode::Ocr, move || {
        if !ticket.current(){return None;}
        let res = worker::ocr_picture(ticket, &pic, &folders);
        Some(Box::new(move |a: &mut App| {
            if a.tools.ocr.job != job {
                return;
            }
            a.tools.ocr.busy = false;
            match res {
                Ok(lines) => {
                    a.tools.ocr.lines = lines;
                    a.tools.ocr.error = None;
                    a.tools.ocr.update_document();
                    if a.tools.ocr.lines.is_empty() {
                        a.tell("No text detected in this area");
                    }
                }
                Err(e) => {
                    a.tools.ocr.error = Some(e);
                }
            }
            a.dirty = true;
        }) as Done)
    }));
}
