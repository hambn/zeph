//! Interactive OCR canvas:
//! - Crop mode: drag a rectangle on a captured screen or image to crop & OCR.
//! - Text selection mode: Google-Assistant / Lens-style clickable & drag-selectable
//!   text overlays right on top of the image, with quick actions (Copy, Translate,
//!   Dictionary, Web search, Library, Crop, Capture).

use super::acts::{self, OcrAct};
use super::state::crop_picture;
use crate::item::Act;
use crate::launcher::view::PAGE;
use crate::launcher::{App, Hit};
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, MUTED, TEXT};
use host::{Host, Key, Mods};
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::glass::Glass;
use paint::text::Weight;
use std::rc::Rc;

/// Height reserved at the bottom of `PAGE` for selected-text preview + action bar.
const BAR_H: f32 = 72.0;
const GAP: f32 = 8.0;

fn fit_rect(bounds: Rect, iw: usize, ih: usize) -> Rect {
    if iw == 0 || ih == 0 || bounds.w <= 0.0 || bounds.h <= 0.0 {
        return bounds;
    }
    let scale = (bounds.w / iw as f32).min(bounds.h / ih as f32);
    let (w, h) = (iw as f32 * scale, ih as f32 * scale);
    rect(bounds.x + (bounds.w - w) / 2.0, bounds.y + (bounds.h - h) / 2.0, w, h)
}

fn norm_rect(a: (f32, f32), b: (f32, f32)) -> Rect {
    let x0 = a.0.min(b.0);
    let y0 = a.1.min(b.1);
    rect(x0, y0, (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.x < b.right() && a.right() > b.x && a.y < b.bottom() && a.bottom() > b.y
}

pub fn draw(a: &mut App, c: &mut Canvas) -> bool {
    if !a.tools.ocr.has_canvas() && !a.tools.ocr.busy && a.tools.ocr.error.is_none() {
        return false;
    }

    let stage = rect(PAGE.x, PAGE.y, PAGE.w, PAGE.h - BAR_H - GAP);
    let bar = rect(PAGE.x, stage.bottom() + GAP, PAGE.w, BAR_H);

    // Stage background.
    c.fill_round(stage, 13.0, Color(0x36000000));
    c.stroke_round(stage, 13.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));

    if let Some(pic) = a.tools.ocr.display_image().cloned() {
        let inner = rect(stage.x + 8.0, stage.y + 8.0, stage.w - 16.0, stage.h - 16.0);
        let dest = fit_rect(inner, pic.w, pic.h);
        a.tools.ocr.image_rect = dest;
        c.picture(&pic, dest, 8.0);
        a.pointer.hits.push((dest, Hit::OcrCanvas));

        let sx = dest.w / pic.w.max(1) as f32;
        let sy = dest.h / pic.h.max(1) as f32;

        if a.tools.ocr.cropping {
            // Dim outside the crop rectangle.
            c.fill_round(dest, 8.0, Color(0x64000000));
            if let (Some(from), Some(to)) = (a.tools.ocr.drag_from, a.tools.ocr.drag_to) {
                let r = clamp_rect(norm_rect(from, to), dest);
                if r.w > 2.0 && r.h > 2.0 {
                    c.clipped(r, |c| c.picture(&pic, dest, 8.0));
                    c.stroke_round(r, 4.0, 2.0, a.kit.accent);
                    // Corner dots for visual clarity.
                    let d = 6.0;
                    for (cx, cy) in [(r.x, r.y), (r.right(), r.y), (r.x, r.bottom()), (r.right(), r.bottom())] {
                        c.fill_round(rect(cx - d / 2.0, cy - d / 2.0, d, d), d / 2.0, Color::WHITE);
                    }
                    let pw = (r.w / sx).round() as usize;
                    let ph = (r.h / sy).round() as usize;
                    let label = format!("{pw}×{ph}");
                    let lw = a.kit.fonts.width(&label, 11.5, Weight::Medium) + 14.0;
                    let pill = rect(r.x.min(dest.right() - lw), (r.y - 24.0).max(dest.y + 4.0), lw, 20.0);
                    c.fill_round(pill, 10.0, Color(0xc8000000));
                    a.kit.middle(c, pill, &label, 11.5, Weight::Medium, TEXT);
                }
            } else {
                let msg = "Drag on the image to crop & read text";
                let mw = a.kit.fonts.width(msg, 13.0, Weight::Medium) + 28.0;
                let pill = rect(dest.x + (dest.w - mw) / 2.0, dest.y + 14.0, mw, 30.0);
                c.glass(pill, &Glass { shadow: 8.0, ..Glass::PILL });
                a.kit.middle(c, pill, msg, 13.0, Weight::Medium, TEXT);
            }
        } else {
            // Interactive Google-Assistant-style selectable text boxes overlaid on the image.
            let lines = a.tools.ocr.lines.clone();
            let selected = a.tools.ocr.selected.clone();
            let mouse = a.pointer.at;
            for (i, seen) in lines.iter().enumerate() {
                let (x0, y0, x1, y1) = seen.line.around();
                let r = rect(dest.x + x0 * sx, dest.y + y0 * sy, ((x1 - x0) * sx).max(6.0), ((y1 - y0) * sy).max(6.0));
                let is_sel = selected.contains(&i);
                let hover = mouse.is_some_and(|m| r.contains(m.0, m.1));
                let fill = if is_sel {
                    a.kit.accent.fade(0.42)
                } else if hover {
                    Color(0x52ffffff)
                } else {
                    Color(0x28ffffff)
                };
                let stroke = if is_sel {
                    a.kit.accent
                } else if hover {
                    Color(0xd0ffffff)
                } else {
                    Color(0x78ffffff)
                };
                c.fill_round(r, 4.0, fill);
                c.stroke_round(r, 4.0, if is_sel { 1.5 } else { 1.0 }, stroke);
                a.pointer.hits.push((r, Hit::Do(a.pointer.doings.len())));
                a.pointer.doings.push(Act::Ocr(OcrAct::ToggleLine(i)));
            }
            // Marquee drag-selection box.
            if let (Some(from), Some(to)) = (a.tools.ocr.drag_from, a.tools.ocr.drag_to) {
                let r = clamp_rect(norm_rect(from, to), dest);
                if r.w > 4.0 && r.h > 4.0 {
                    c.fill_round(r, 4.0, a.kit.accent.fade(0.22));
                    c.stroke_round(r, 4.0, 1.5, a.kit.accent);
                }
            }
        }
    } else if !a.tools.ocr.full_text.is_empty() {
        // Text-only result (e.g. file without previewable image).
        let text = a.tools.ocr.full_text.clone();
        let mut y = stage.y + 18.0;
        for line in text.lines().take(16) {
            a.kit.line(c, stage.x + 16.0, y, stage.w - 32.0, line, 13.5, Weight::Regular, TEXT);
            y += 22.0;
        }
    }

    // Status pill while OCR is running or on error.
    if a.tools.ocr.busy {
        let msg = "Reading text…";
        let mw = a.kit.fonts.width(msg, 13.5, Weight::Medium) + 32.0;
        let pill = rect(stage.x + (stage.w - mw) / 2.0, stage.y + (stage.h - 34.0) / 2.0, mw, 34.0);
        c.glass(pill, &Glass { shadow: 10.0, ..Glass::PILL });
        a.kit.middle(c, pill, msg, 13.5, Weight::Medium, TEXT);
    } else if let Some(err) = a.tools.ocr.error.clone() {
        let ew = (a.kit.fonts.width(&err, 13.0, Weight::Medium) + 36.0).min(stage.w - 32.0);
        let pill = rect(stage.x + (stage.w - ew) / 2.0, stage.y + (stage.h - 68.0) / 2.0, ew, 34.0);
        c.fill_round(pill, 10.0, Color(0xd0221618));
        c.stroke_round(pill, 10.0, 1.0, Color(0x90e5484d));
        a.kit.middle(c, pill, &err, 12.5, Weight::Medium, TEXT);
        let btn = rect(stage.x + (stage.w - 140.0) / 2.0, pill.bottom() + 8.0, 140.0, 30.0);
        let hover = a.pointer.at.is_some_and(|m| btn.contains(m.0, m.1));
        c.fill_round(btn, 8.0, a.kit.accent.fade(if hover { 0.45 } else { 0.28 }));
        a.kit.middle(c, btn, "Open Models", 13.0, Weight::Medium, TEXT);
        a.pointer.hits.push((btn, Hit::Do(a.pointer.doings.len())));
        a.pointer.doings.push(Act::Settings("models".into()));
    }

    // Bottom preview + quick-action bar.
    c.fill_round(bar, 13.0, Color(0x36000000));
    c.stroke_round(bar, 13.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));
    a.pointer.hits.push((bar, Hit::Solid));

    let preview = if a.tools.ocr.cropping {
        format!("{} · Drag to select crop area, or click Read full", a.tools.ocr.label)
    } else if a.tools.ocr.busy {
        format!("{} · Running OCR…", a.tools.ocr.label)
    } else {
        let active = a.tools.ocr.active_text().replace('\n', "  ");
        if active.is_empty() {
            format!("{} · No text detected", a.tools.ocr.label)
        } else if !a.tools.ocr.selected.is_empty() {
            format!("Selected ({}): {}", a.tools.ocr.selected.len(), active)
        } else {
            format!("{} lines · {}", a.tools.ocr.lines.len().max(1), active)
        }
    };
    let preview_color = if a.tools.ocr.selected.is_empty() { MUTED } else { TEXT };
    a.kit.line(c, bar.x + 14.0, bar.y + 18.0, bar.w - 28.0, &preview, 12.5, Weight::Medium, preview_color);

    // Quick-action buttons.
    let buttons: Vec<(Glyph, &str, Act)> = if a.tools.ocr.cropping {
        vec![
            (Glyph::Scan, "Read full", Act::Ocr(OcrAct::ReadFull)),
            (Glyph::Screen, "Recapture", Act::Ocr(OcrAct::Capture)),
            (Glyph::Close, "Back", Act::Ocr(OcrAct::Clear)),
        ]
    } else {
        let mut v = Vec::new();
        if !a.tools.ocr.active_text().is_empty() {
            v.push((Glyph::Copy, "Copy", Act::Ocr(OcrAct::Copy)));
            v.push((Glyph::Translate, "Translate", Act::Ocr(OcrAct::Translate)));
            v.push((Glyph::Book, "Define", Act::Ocr(OcrAct::Define)));
            v.push((Glyph::Globe, "Web", Act::Ocr(OcrAct::WebSearch)));
            v.push((Glyph::Star, "Library", Act::Ocr(OcrAct::SaveLibrary)));
            if a.tools.ocr.lines.len() > 1 && a.tools.ocr.selected.len() < a.tools.ocr.lines.len() {
                v.push((Glyph::Check, "All", Act::Ocr(OcrAct::SelectAll)));
            }
        }
        if a.tools.ocr.source.is_some() {
            v.push((Glyph::Crop, "Crop", Act::Ocr(OcrAct::StartCrop)));
        }
        v.push((Glyph::Screen, "Capture", Act::Ocr(OcrAct::Capture)));
        v.push((Glyph::Close, "Back", Act::Ocr(OcrAct::Clear)));
        v
    };

    let mut bx = bar.x + 12.0;
    let by = bar.y + 34.0;
    let bh = 28.0;
    for (i, (glyph, label, action)) in buttons.into_iter().enumerate() {
        let tw = a.kit.fonts.width(label, 12.5, Weight::Medium);
        let bw = tw + 34.0;
        if bx + bw > bar.right() - 10.0 {
            break;
        }
        let r = rect(bx, by, bw, bh);
        let hover = a.pointer.at.is_some_and(|m| r.contains(m.0, m.1));
        let bg = if i == 0 {
            a.kit.accent.fade(if hover { 0.45 } else { 0.3 })
        } else {
            Color(if hover { 0x2effffff } else { 0x18ffffff })
        };
        c.fill_round(r, 8.0, bg);
        a.kit.glyphs.draw(c, glyph, r.x + 8.0, r.y + 7.0, 14.0, if hover || i == 0 { TEXT } else { FAINT.mix(TEXT, 0.7) });
        a.kit.line(c, r.x + 26.0, r.y + bh / 2.0, tw + 4.0, label, 12.5, Weight::Medium, TEXT);
        a.pointer.hits.push((r, Hit::Do(a.pointer.doings.len())));
        a.pointer.doings.push(action);
        bx += bw + 6.0;
    }

    true
}

fn clamp_rect(r: Rect, bounds: Rect) -> Rect {
    let x0 = r.x.clamp(bounds.x, bounds.right());
    let y0 = r.y.clamp(bounds.y, bounds.bottom());
    let x1 = r.right().clamp(bounds.x, bounds.right());
    let y1 = r.bottom().clamp(bounds.y, bounds.bottom());
    rect(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

pub fn dragged(a: &mut App, from: (f32, f32), to: (f32, f32)) {
    if a.tools.ocr.drag_from.is_none() {
        a.tools.ocr.drag_from = Some(from);
    }
    a.tools.ocr.drag_to = Some(to);
    a.dirty = true;
}

/// Called when the user releases the mouse button after dragging on `Hit::OcrCanvas`.
pub fn released(a: &mut App) {
    let (Some(from), Some(to)) = (a.tools.ocr.drag_from.take(), a.tools.ocr.drag_to.take()) else {
        return;
    };
    let dest = a.tools.ocr.image_rect;
    let r = clamp_rect(norm_rect(from, to), dest);

    if a.tools.ocr.cropping {
        if r.w < 12.0 || r.h < 12.0 {
            a.dirty = true;
            return;
        }
        let Some(src) = a.tools.ocr.source.clone() else { return };
        let sx = src.w as f32 / dest.w.max(1.0);
        let sy = src.h as f32 / dest.h.max(1.0);
        let x0 = ((r.x - dest.x) * sx).floor().max(0.0) as usize;
        let y0 = ((r.y - dest.y) * sy).floor().max(0.0) as usize;
        let x1 = ((r.right() - dest.x) * sx).ceil().min(src.w as f32) as usize;
        let y1 = ((r.bottom() - dest.y) * sy).ceil().min(src.h as f32) as usize;
        if let Some(cropped) = crop_picture(&src, x0, y0, x1, y1) {
            a.tools.ocr.cropping = false;
            a.tools.ocr.image = Some(Rc::new(cropped.clone()));
            acts::run_ocr_on_picture(a, cropped);
        }
        return;
    }

    // In interactive text-selection mode: drag marquee selects all intersecting text boxes;
    // a tiny click on empty background clears the selection.
    if r.w < 6.0 && r.h < 6.0 {
        a.tools.ocr.selected.clear();
        a.dirty = true;
        return;
    }
    let Some(pic) = a.tools.ocr.display_image() else { return };
    let sx = dest.w / pic.w.max(1) as f32;
    let sy = dest.h / pic.h.max(1) as f32;
    let mut picked = Vec::new();
    for (i, seen) in a.tools.ocr.lines.iter().enumerate() {
        let (x0, y0, x1, y1) = seen.line.around();
        let box_rect = rect(dest.x + x0 * sx, dest.y + y0 * sy, ((x1 - x0) * sx).max(6.0), ((y1 - y0) * sy).max(6.0));
        if intersects(r, box_rect) {
            picked.push(i);
        }
    }
    a.tools.ocr.selected = picked;
    a.dirty = true;
}

pub fn key(a: &mut App, key: Key, letter: char, mods: Mods, host: &mut dyn Host) -> bool {
    if !a.tools.ocr.has_canvas() {
        return false;
    }
    if mods.ctrl && letter == 'c' && a.field.selected().is_empty() {
        acts::run(a, OcrAct::Copy, host);
        return true;
    }
    match key {
        Key::Escape => {
            if a.tools.ocr.cropping && a.tools.ocr.image.is_some() && !a.tools.ocr.lines.is_empty() {
                a.tools.ocr.cropping = false;
                a.tools.ocr.drag_from = None;
                a.tools.ocr.drag_to = None;
            } else if !a.tools.ocr.selected.is_empty() {
                a.tools.ocr.selected.clear();
            } else {
                a.tools.ocr.clear();
                a.rebuild(true);
            }
            a.dirty = true;
            true
        }
        Key::Enter => {
            if a.tools.ocr.cropping {
                acts::run(a, OcrAct::ReadFull, host);
            } else {
                acts::run(a, OcrAct::Copy, host);
            }
            true
        }
        _ => false,
    }
}
