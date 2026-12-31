//! Clean, interactive Live Speech-to-Text UI canvas:
//! - Selective audio source pills (Microphone, System sound, Everything, and
//!   every active audio application) + Model/Language + Direct input toggle.
//! - Live Record/Stop bar with 28-bar animated waveform meter & elapsed timer.
//! - Interactive transcript view (live streaming partials + timestamped segments
//!   with individually clickable & marquee drag-selectable words).
//! - Quick action bar (Copy, Insert, Translate, Define, Web, Library, Speak, All, Clear).

use super::acts::{self, SttAct};
use super::state::{WordBox, fmt_time};
use crate::item::Act;
use crate::launcher::view::PAGE;
use crate::launcher::{App, Hit};
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, LINE, MUTED, TEXT};
use host::system::AudioSourceKind;
use host::{Host, Key, Mods};
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::text::Weight;

const TOP_H: f32 = 42.0;
const CTRL_H: f32 = 48.0;
const BAR_H: f32 = 72.0;
const GAP: f32 = 8.0;

const SKY: Color = Color::rgb(0x38bdf8);
const RED: Color = Color::rgb(0xe5484d);
const GREEN: Color = Color::rgb(0x34d399);

fn norm_rect(a: (f32, f32), b: (f32, f32)) -> Rect {
    rect(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.x < b.right() && a.right() > b.x && a.y < b.bottom() && a.bottom() > b.y
}

fn source_glyph(kind: AudioSourceKind) -> Glyph {
    match kind {
        AudioSourceKind::Mic => Glyph::Mic,
        AudioSourceKind::System => Glyph::Volume,
        AudioSourceKind::App => Glyph::Apps,
        AudioSourceKind::All => Glyph::Pulse,
    }
}

pub fn draw(a: &mut App, c: &mut Canvas) -> bool {
    let top = rect(PAGE.x, PAGE.y, PAGE.w, TOP_H);
    let ctrl = rect(PAGE.x, top.bottom() + GAP, PAGE.w, CTRL_H);
    let stage = rect(PAGE.x, ctrl.bottom() + GAP, PAGE.w, (PAGE.h - TOP_H - CTRL_H - BAR_H - GAP * 3.0).max(120.0));
    let bar = rect(PAGE.x, stage.bottom() + GAP, PAGE.w, BAR_H);
    a.tools.stt.stage_rect = stage;

    draw_source_bar(a, c, top);
    draw_control_bar(a, c, ctrl);
    draw_stage(a, c, stage);
    draw_action_bar(a, c, bar);

    true
}

fn draw_source_bar(a: &mut App, c: &mut Canvas, r: Rect) {
    c.fill_round(r, 12.0, Color(0x34000000));
    c.stroke_round(r, 12.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));
    a.pointer.hits.push((r, Hit::Solid));

    let mouse = a.pointer.at;

    // Right-aligned controls: Direct input toggle + Language pill + Refresh button
    let mut rx = r.right() - 8.0;

    // Refresh apps/sources button
    let ref_r = rect(rx - 28.0, r.y + 7.0, 28.0, 28.0);
    let rh = mouse.is_some_and(|m| ref_r.contains(m.0, m.1));
    c.fill_round(ref_r, 8.0, Color(if rh { 0x28ffffff } else { 0x14ffffff }));
    a.kit.glyphs.center(c, Glyph::Restart, ref_r, 14.0, if rh { TEXT } else { MUTED });
    a.pointer.hits.push((ref_r, Hit::Do(a.pointer.doings.len())));
    a.pointer.doings.push(Act::Stt(SttAct::RefreshSources));
    rx = ref_r.x - 6.0;

    // Direct input toggle pill
    let direct_on = a.tools.stt.direct_input;
    let direct_label = if direct_on { "Direct input: On" } else { "Direct input" };
    let dw = a.kit.fonts.width(direct_label, 12.0, Weight::Medium) + 28.0;
    let dir_r = rect(rx - dw, r.y + 7.0, dw, 28.0);
    let dh = mouse.is_some_and(|m| dir_r.contains(m.0, m.1));
    let dbg = if direct_on {
        GREEN.fade(if dh { 0.42 } else { 0.28 })
    } else {
        Color(if dh { 0x28ffffff } else { 0x14ffffff })
    };
    c.fill_round(dir_r, 8.0, dbg);
    if direct_on {
        c.stroke_round(dir_r, 8.0, 1.0, GREEN.fade(0.55));
    }
    a.kit.glyphs.draw(c, Glyph::Keyboard, dir_r.x + 8.0, dir_r.y + 7.5, 13.0, if direct_on { GREEN.mix(Color::WHITE, 0.4) } else { MUTED });
    a.kit.line(c, dir_r.x + 24.0, dir_r.y + 14.0, dw - 26.0, direct_label, 12.0, Weight::Medium, TEXT);
    a.pointer.hits.push((dir_r, Hit::Do(a.pointer.doings.len())));
    a.pointer.doings.push(Act::Stt(SttAct::ToggleDirect));
    rx = dir_r.x - 6.0;

    // Language pill (when model supports multiple languages)
    let lang = a.tools.stt.active_lang();
    if !lang.is_empty() && !a.tools.stt.downloaded.is_empty() {
        let lbl = lang.to_uppercase();
        let lw = a.kit.fonts.width(&lbl, 11.5, Weight::Medium) + 18.0;
        let lr = rect(rx - lw, r.y + 7.0, lw, 28.0);
        let lh = mouse.is_some_and(|m| lr.contains(m.0, m.1));
        c.fill_round(lr, 8.0, Color(if lh { 0x28ffffff } else { 0x14ffffff }));
        a.kit.middle(c, lr, &lbl, 11.5, Weight::Medium, SKY.mix(Color::WHITE, 0.35));
        a.pointer.hits.push((lr, Hit::Do(a.pointer.doings.len())));
        a.pointer.doings.push(Act::Stt(SttAct::CycleLang));
        rx = lr.x - 6.0;
    }

    // Left-aligned selectable audio source pills (Mic, System, Everything, active Apps)
    let sources = a.tools.stt.sources.clone();
    let active_idx = a.tools.stt.source_idx;
    let mut sx = r.x + 8.0;
    for (i, src) in sources.iter().enumerate() {
        let selected = i == active_idx;
        let short = if src.name.chars().count() > 16 {
            format!("{}…", src.name.chars().take(15).collect::<String>())
        } else {
            src.name.clone()
        };
        let pw = a.kit.fonts.width(&short, 12.0, Weight::Medium) + 32.0;
        if sx + pw > rx - 4.0 {
            break;
        }
        let pr = rect(sx, r.y + 7.0, pw, 28.0);
        let ph = mouse.is_some_and(|m| pr.contains(m.0, m.1));
        let bg = if selected {
            SKY.fade(if ph { 0.44 } else { 0.30 })
        } else {
            Color(if ph { 0x26ffffff } else { 0x12ffffff })
        };
        c.fill_round(pr, 8.0, bg);
        if selected {
            c.stroke_round(pr, 8.0, 1.0, SKY.fade(0.6));
        }
        let g = source_glyph(src.kind);
        a.kit.glyphs.draw(c, g, pr.x + 8.0, pr.y + 7.5, 13.5, if selected { SKY.mix(Color::WHITE, 0.35) } else { MUTED });
        a.kit.line(c, pr.x + 25.0, pr.y + 14.0, pw - 28.0, &short, 12.0, Weight::Medium, if selected { TEXT } else { MUTED });
        a.pointer.hits.push((pr, Hit::Do(a.pointer.doings.len())));
        a.pointer.doings.push(Act::Stt(SttAct::SelectSource(i)));
        sx += pw + 6.0;
    }
}

fn draw_control_bar(a: &mut App, c: &mut Canvas, r: Rect) {
    let live = a.tools.stt.listening || a.tools.stt.loading;
    c.fill_round(r, 12.0, Color(0x34000000));
    c.stroke_round(
        r,
        12.0,
        1.0,
        if live { Fill::Solid(RED.fade(0.45)) } else { Fill::Down(Color(0x1cffffff), Color(0x0affffff)) },
    );
    a.pointer.hits.push((r, Hit::Solid));

    let mouse = a.pointer.at;

    // Primary Start / Stop pill button
    let btn_label = if a.tools.stt.loading {
        "Starting…"
    } else if a.tools.stt.listening {
        "Stop"
    } else {
        "Start listening"
    };
    let bw = a.kit.fonts.width(btn_label, 13.0, Weight::Medium) + 38.0;
    let btn = rect(r.x + 9.0, r.y + 8.0, bw.max(106.0), 32.0);
    let bh = mouse.is_some_and(|m| btn.contains(m.0, m.1));
    let bg = if live {
        RED.mix(Color::WHITE, if bh { 0.1 } else { 0.0 })
    } else {
        SKY.fade(if bh { 0.52 } else { 0.36 })
    };
    c.fill_round(btn, 9.0, bg);
    if live {
        c.fill_round(rect(btn.x + 12.0, btn.y + 11.0, 10.0, 10.0), 2.5, Color::WHITE);
    } else {
        a.kit.glyphs.draw(c, Glyph::Mic, btn.x + 10.0, btn.y + 8.5, 15.0, Color::WHITE);
    }
    a.kit.line(c, btn.x + 28.0, btn.y + 16.0, btn.w - 32.0, btn_label, 13.0, Weight::Medium, Color::WHITE);
    a.pointer.hits.push((btn, Hit::Do(a.pointer.doings.len())));
    a.pointer.doings.push(Act::Stt(SttAct::ToggleRecord));

    // Model selector pill on far right
    let mut right = r.right() - 10.0;
    if let Some(m) = a.tools.stt.active_model().cloned() {
        let mshort = m.name.replace("TinyASR · ", "");
        let mlbl = if mshort.chars().count() > 22 {
            format!("{}…", mshort.chars().take(21).collect::<String>())
        } else {
            mshort
        };
        let mw = a.kit.fonts.width(&mlbl, 11.5, Weight::Medium) + 20.0;
        let mr = rect(right - mw, r.y + 10.0, mw, 28.0);
        let mh = mouse.is_some_and(|m| mr.contains(m.0, m.1));
        c.fill_round(mr, 8.0, Color(if mh { 0x24ffffff } else { 0x12ffffff }));
        a.kit.middle(c, mr, &mlbl, 11.5, Weight::Medium, MUTED);
        a.pointer.hits.push((mr, Hit::Do(a.pointer.doings.len())));
        a.pointer.doings.push(Act::Stt(SttAct::CycleModel));
        right = mr.x - 10.0;
    }

    // Timer
    let timer = fmt_time(a.tools.stt.elapsed_secs * 1000);
    let tw = a.kit.fonts.width(&timer, 13.0, Weight::Medium) + 8.0;
    a.kit.right(c, right, r.y + r.h / 2.0, tw, &timer, 13.0, Weight::Medium, if live { TEXT } else { MUTED });
    right -= tw + 10.0;

    // 28-bar live waveform visualizer + status line
    let wave_x = btn.right() + 14.0;
    let wave_w = (right - wave_x).min(168.0).max(0.0);
    if wave_w >= 84.0 {
        let n = a.tools.stt.levels.len().max(1);
        let step = wave_w / n as f32;
        let bw = (step - 2.0).max(2.0);
        let mid = r.y + r.h / 2.0;
        for (i, &lvl) in a.tools.stt.levels.iter().enumerate() {
            let h = if live { (lvl * 26.0).clamp(4.0, 26.0) } else { 4.0 };
            let col = if live { SKY.mix(Color::WHITE, lvl * 0.45) } else { Color(0x28ffffff) };
            c.fill_round(rect(wave_x + i as f32 * step, mid - h / 2.0, bw, h), bw / 2.0, col);
        }
        let sx = wave_x + wave_w + 12.0;
        let sroom = (right - sx).max(0.0);
        if sroom > 40.0 {
            let status = a.tools.stt.status.clone();
            a.kit.line(c, sx, r.y + r.h / 2.0, sroom, &status, 12.0, Weight::Regular, if live { TEXT } else { MUTED });
        }
    }
}

fn draw_stage(a: &mut App, c: &mut Canvas, stage: Rect) {
    c.fill_round(stage, 13.0, Color(0x36000000));
    c.stroke_round(stage, 13.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));
    a.pointer.hits.push((stage, Hit::SttStage));
    a.tools.stt.word_boxes.clear();

    let mouse = a.pointer.at;

    // Missing model onboarding state
    if a.tools.stt.downloaded.is_empty() && a.tools.stt.segments.is_empty() {
        let title = "No Telegram TinyASR model downloaded yet";
        let sub = "Download an ultra-lightweight ~32 MB TinyASR pack for 100% offline live speech recognition";
        a.kit.middle(c, rect(stage.x + 20.0, stage.y + stage.h * 0.30, stage.w - 40.0, 24.0), title, 15.0, Weight::Medium, TEXT);
        a.kit.middle(c, rect(stage.x + 20.0, stage.y + stage.h * 0.30 + 26.0, stage.w - 40.0, 20.0), sub, 12.5, Weight::Regular, MUTED);
        let btn = rect(stage.x + (stage.w - 210.0) / 2.0, stage.y + stage.h * 0.30 + 58.0, 210.0, 32.0);
        let bh = mouse.is_some_and(|m| btn.contains(m.0, m.1));
        c.fill_round(btn, 9.0, SKY.fade(if bh { 0.5 } else { 0.34 }));
        a.kit.middle(c, btn, "Open Speech to text Models", 13.0, Weight::Medium, Color::WHITE);
        a.pointer.hits.push((btn, Hit::Do(a.pointer.doings.len())));
        a.pointer.doings.push(Act::Stt(SttAct::OpenModels));
        return;
    }

    // Error state
    if let Some(err) = a.tools.stt.error.clone() {
        let ew = (a.kit.fonts.width(&err, 12.5, Weight::Medium) + 32.0).min(stage.w - 32.0);
        let pill = rect(stage.x + (stage.w - ew) / 2.0, stage.y + 16.0, ew, 32.0);
        c.fill_round(pill, 9.0, Color(0xd0261618));
        c.stroke_round(pill, 9.0, 1.0, RED.fade(0.65));
        a.kit.middle(c, pill, &err, 12.5, Weight::Medium, TEXT);
    }

    let segments = a.tools.stt.segments.clone();
    let partial = a.tools.stt.partial.clone();
    let selected = a.tools.stt.selected_words.clone();

    if segments.is_empty() && partial.is_empty() {
        let src = a.tools.stt.active_source().map_or("Microphone", |s| s.name.as_str());
        let title = if a.tools.stt.listening {
            format!("Listening to {src}… speak now")
        } else if a.tools.stt.loading {
            "Loading Telegram TinyASR model…".into()
        } else {
            format!("Ready to transcribe {src}")
        };
        let sub = "Press Space to start/stop · Click or drag words to select for Copy or Translate · Toggle Direct input to type anywhere";
        a.kit.middle(c, rect(stage.x + 20.0, stage.y + stage.h * 0.42 - 14.0, stage.w - 40.0, 22.0), &title, 14.5, Weight::Medium, TEXT);
        a.kit.middle(c, rect(stage.x + 20.0, stage.y + stage.h * 0.42 + 14.0, stage.w - 40.0, 20.0), sub, 12.0, Weight::Regular, MUTED);
        return;
    }

    let inner = stage.inset(10.0);
    let mut y = inner.y + 4.0 - a.tools.stt.scroll;
    let start_y = y;
    let mut global_idx = 0usize;

    c.clipped(inner, |c| {
        for (si, seg) in segments.iter().enumerate() {
            // Clickable timestamp pill selects the entire segment.
            let ts = fmt_time(seg.start_ms);
            let ts_r = rect(inner.x + 2.0, y, 42.0, 22.0);
            let tsh = mouse.is_some_and(|m| ts_r.contains(m.0, m.1));
            c.fill_round(ts_r, 6.0, Color(if tsh { 0x28ffffff } else { 0x12ffffff }));
            a.kit.middle(c, ts_r, &ts, 11.0, Weight::Medium, if tsh { TEXT } else { FAINT });
            if ts_r.bottom() >= inner.y && ts_r.y <= inner.bottom() {
                a.pointer.hits.push((ts_r, Hit::Do(a.pointer.doings.len())));
                a.pointer.doings.push(Act::Stt(SttAct::ToggleSegment(si)));
            }

            let left = ts_r.right() + 10.0;
            let right = inner.right() - 6.0;
            let mut wx = left;
            let mut wy = y;
            for word in seg.text.split_whitespace() {
                let ww = a.kit.fonts.width(word, 13.8, Weight::Regular) + 8.0;
                if wx + ww > right && wx > left {
                    wx = left;
                    wy += 24.0;
                }
                let wr = rect(wx, wy, ww, 22.0);
                let is_sel = selected.contains(&global_idx);
                let wh = mouse.is_some_and(|m| wr.contains(m.0, m.1));
                if wr.bottom() >= inner.y && wr.y <= inner.bottom() {
                    if is_sel {
                        c.fill_round(wr, 5.0, a.kit.accent.fade(0.42));
                        c.stroke_round(wr, 5.0, 1.0, a.kit.accent.fade(0.75));
                    } else if wh {
                        c.fill_round(wr, 5.0, Color(0x22ffffff));
                    }
                    a.kit.middle(c, wr, word, 13.8, Weight::Regular, TEXT);
                    a.pointer.hits.push((wr, Hit::Do(a.pointer.doings.len())));
                    a.pointer.doings.push(Act::Stt(SttAct::ToggleWord(global_idx)));
                    a.tools.stt.word_boxes.push(WordBox { global_idx, rect: wr });
                }
                wx += ww + 2.0;
                global_idx += 1;
            }
            y = wy + 30.0;
            if si + 1 < segments.len() {
                c.fill_rect(rect(left, y - 5.0, right - left, 1.0), LINE);
            }
        }

        // Live streaming partial text at the bottom.
        if !partial.trim().is_empty() {
            let live_r = rect(inner.x + 2.0, y, 42.0, 22.0);
            c.fill_round(live_r, 6.0, SKY.fade(0.24));
            a.kit.middle(c, live_r, "LIVE", 10.0, Weight::Bold, SKY.mix(Color::WHITE, 0.35));
            let left = live_r.right() + 10.0;
            let lines = a.kit.fonts.wrap(partial.trim(), 13.8, Weight::Regular, inner.right() - left - 6.0, 4);
            for (i, line) in lines.iter().enumerate() {
                a.kit.line(c, left, y + 11.0 + i as f32 * 21.0, inner.right() - left, line, 13.8, Weight::Regular, MUTED.mix(TEXT, 0.35));
            }
            y += lines.len().max(1) as f32 * 21.0 + 10.0;
        }

        // Marquee drag-selection box
        if let (Some(from), Some(to)) = (a.tools.stt.drag_from, a.tools.stt.drag_to) {
            let r = norm_rect(from, to);
            if r.w > 4.0 && r.h > 4.0 {
                c.fill_round(r, 5.0, a.kit.accent.fade(0.2));
                c.stroke_round(r, 5.0, 1.5, a.kit.accent);
            }
        }
    });

    a.tools.stt.content_h = (y - start_y + 12.0).max(0.0);
    let max_scroll = (a.tools.stt.content_h - inner.h).max(0.0);
    if a.tools.stt.listening {
        // Auto-follow live transcript at the bottom while recording.
        a.tools.stt.scroll = max_scroll;
    } else {
        a.tools.stt.scroll = a.tools.stt.scroll.clamp(0.0, max_scroll);
    }
}

fn draw_action_bar(a: &mut App, c: &mut Canvas, bar: Rect) {
    c.fill_round(bar, 13.0, Color(0x36000000));
    c.stroke_round(bar, 13.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));
    a.pointer.hits.push((bar, Hit::Solid));

    let active = a.tools.stt.active_text();
    let sel_count = a.tools.stt.selected_words.len();
    let total = a.tools.stt.total_words();
    let preview = if active.is_empty() {
        "No transcript yet · Start listening to transcribe live".into()
    } else if sel_count > 0 {
        format!("Selected ({sel_count} words): {active}")
    } else {
        format!("Transcript ({total} words): {active}")
    };
    a.kit.line(c, bar.x + 14.0, bar.y + 18.0, bar.w - 28.0, &preview, 12.5, Weight::Medium, if sel_count > 0 { TEXT } else { MUTED });

    let mut buttons: Vec<(Glyph, &str, Act)> = Vec::new();
    if !active.is_empty() {
        buttons.push((Glyph::Copy, "Copy", Act::Stt(SttAct::Copy)));
        buttons.push((Glyph::Keyboard, "Insert", Act::Stt(SttAct::Insert)));
        buttons.push((Glyph::Translate, "Translate", Act::Stt(SttAct::Translate)));
        buttons.push((Glyph::Book, "Define", Act::Stt(SttAct::Define)));
        buttons.push((Glyph::Globe, "Web", Act::Stt(SttAct::WebSearch)));
        buttons.push((Glyph::Star, "Library", Act::Stt(SttAct::SaveLibrary)));
        if crate::desk::system().speaks() {
            buttons.push((Glyph::Volume, "Speak", Act::Stt(SttAct::Speak)));
        }
        if total > 1 && sel_count < total {
            buttons.push((Glyph::Check, "All", Act::Stt(SttAct::SelectAll)));
        }
        buttons.push((Glyph::Trash, "Clear", Act::Stt(SttAct::ClearTranscript)));
    } else {
        buttons.push((Glyph::Gear, "Models", Act::Stt(SttAct::OpenModels)));
    }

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
        let bg = if i == 0 && !active.is_empty() {
            a.kit.accent.fade(if hover { 0.45 } else { 0.30 })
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
}

pub fn dragged(a: &mut App, from: (f32, f32), to: (f32, f32)) {
    if a.tools.stt.drag_from.is_none() {
        a.tools.stt.drag_from = Some(from);
    }
    a.tools.stt.drag_to = Some(to);
    a.dirty = true;
}

pub fn released(a: &mut App) {
    let (Some(from), Some(to)) = (a.tools.stt.drag_from.take(), a.tools.stt.drag_to.take()) else {
        return;
    };
    let r = norm_rect(from, to);
    if r.w < 6.0 && r.h < 6.0 {
        a.tools.stt.selected_words.clear();
        a.dirty = true;
        return;
    }
    let mut picked = Vec::new();
    for wb in &a.tools.stt.word_boxes {
        if intersects(r, wb.rect) {
            picked.push(wb.global_idx);
        }
    }
    picked.sort_unstable();
    picked.dedup();
    a.tools.stt.selected_words = picked;
    a.dirty = true;
}

pub fn wheel(a: &mut App, dy: f32) -> bool {
    let max_scroll = (a.tools.stt.content_h - (a.tools.stt.stage_rect.h - 20.0)).max(0.0);
    if max_scroll <= 0.0 {
        return false;
    }
    a.tools.stt.scroll = (a.tools.stt.scroll - dy * 32.0).clamp(0.0, max_scroll);
    a.dirty = true;
    true
}

pub fn key(a: &mut App, key: Key, letter: char, mods: Mods, host: &mut dyn Host) -> bool {
    if mods.ctrl && letter == 'c' && a.field.selected().is_empty() {
        acts::run(a, SttAct::Copy, host);
        return true;
    }
    if mods.ctrl && letter == 'a' && a.field.text.is_empty() {
        acts::run(a, SttAct::SelectAll, host);
        return true;
    }
    match key {
        Key::Char(' ') if a.field.text.is_empty() => {
            acts::run(a, SttAct::ToggleRecord, host);
            true
        }
        Key::Escape => {
            if !a.tools.stt.selected_words.is_empty() {
                a.tools.stt.selected_words.clear();
                a.dirty = true;
                true
            } else if a.tools.stt.listening || a.tools.stt.loading {
                acts::run(a, SttAct::StopRecord, host);
                true
            } else {
                false
            }
        }
        Key::Enter if a.field.text.is_empty() && !a.tools.stt.active_text().is_empty() => {
            acts::run(a, SttAct::Copy, host);
            true
        }
        _ => false,
    }
}
