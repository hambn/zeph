//! Discover: a compact list with technical information on the detail page.

use super::controls::write;
use super::{RED, WARN, bar, column, over, page_view, turn};
use crate::control::models::BROWSE_DRAFT;
use crate::control::{ControlApp, Do, Hit, Menu, Scrolls};
use crate::prefs;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{CARD, FAINT, MUTED, TEXT};
use engine::files;
use engine::models::{Remote, SOURCES, STT, TTS};
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::text::Weight;
use std::sync::atomic::Ordering::Relaxed;

const CARD_H: f32 = 68.0;
const CARD_GAP: f32 = 6.0;

fn kind_style(kind: &str) -> (Glyph, Color, &'static str, &'static str) {
    match kind {
        STT => (Glyph::Mic, Color::rgb(0x38bdf8), "STT", "Speech to text"),
        TTS => (Glyph::Volume, Color::rgb(0xa78bfa), "TTS", "Text to speech"),
        _ => (Glyph::Scan, Color::rgb(0x34d399), "OCR", "OCR"),
    }
}

pub(super) fn draw(a: &mut ControlApp, c: &mut Canvas) {
    if let Some((kind, id)) = a.browse_detail.clone() {
        if let Some(rm) =
            a.browse_results.iter().find(|r| r.kind == kind && r.id == id && (r.kind != TTS || crate::models::piper_available())).cloned()
        {
            detail(a, c, &rm);
            return;
        }
        a.browse_detail = None;
    }
    grid(a, c);
}

fn progress_banner(a: &mut ControlApp, c: &mut Canvas, x: f32, y: f32, w: f32, view: Rect) -> f32 {
    let Some(g) = a.active_download() else { return y };
    let (names, got, size, stopping) = (g.names.clone(), g.got, g.size, g.stop.load(Relaxed));
    let r = rect(x, y, w, 66.0);
    c.fill_round(r, 13.0, CARD);
    c.stroke_round(r, 13.0, 1.0, a.kit.accent.fade(0.45));
    a.kit.glyphs.draw(c, Glyph::Download, r.x + 14.0, r.y + 14.0, 18.0, a.kit.accent);
    let sub = if size > 0 {
        format!("{} of {} · verifying compatibility on completion", files::size(got), files::size(size))
    } else {
        format!("{} · verifying compatibility on completion", files::size(got))
    };
    a.kit.line(c, r.x + 40.0, r.y + 19.0, w - 130.0, &format!("Downloading {names}"), 13.5, Weight::Medium, TEXT);
    a.kit.line(c, r.x + 40.0, r.y + 36.0, w - 130.0, &sub, 12.0, Weight::Regular, MUTED);
    if !stopping {
        let stop_r = rect(r.right() - 74.0, r.y + 14.0, 60.0, 26.0);
        let hover = over(a, stop_r, view);
        c.fill_round(stop_r, 8.0, RED.fade(if hover { 0.34 } else { 0.22 }));
        a.kit.middle(c, stop_r, "Stop", 12.5, Weight::Medium, RED.mix(Color::WHITE, 0.35));
        a.hits.push((stop_r, view, Hit::Do(Do::Halt)));
    }
    let frac = if size > 0 { (got as f32 / size as f32).clamp(0.0, 1.0) } else { 0.35 };
    let k = turn(a, "store.progress", frac).clamp(0.0, 1.0);
    let bar_r = rect(r.x + 14.0, r.bottom() - 12.0, w - 28.0, 5.0);
    c.fill_round(bar_r, 2.5, Color(0x18ffffff));
    c.fill_round(rect(bar_r.x, bar_r.y, (bar_r.w * k).max(6.0), 5.0), 2.5, a.kit.accent);
    y + r.h + 14.0
}

fn dropdown(a: &mut ControlApp, c: &mut Canvas, r: Rect, prefix: &str, value: &str, key: &'static str, view: Rect) {
    let open = matches!(&a.shade, Some(Menu::Pick(o, _)) if o.key == key);
    let k = if open { 1.0 - a.grow.at.clamp(0.0, 1.0) } else { 1.0 };
    let hover = over(a, r, view);
    c.faded(k, |c| {
        c.fill_round(r, 9.0, Color(if hover { 0x2cffffff } else { 0x1affffff }));
        c.stroke_round(r, 9.0, 1.0, Color(if hover { 0x30ffffff } else { 0x18ffffff }));
        let mut x = r.x + 11.0;
        if !prefix.is_empty() {
            let pw = a.kit.line(c, x, r.y + r.h / 2.0, 80.0, prefix, 12.0, Weight::Regular, FAINT);
            x += pw + 5.0;
        }
        let room = (r.right() - 24.0 - x).max(30.0);
        a.kit.line(c, x, r.y + r.h / 2.0, room, value, 13.0, Weight::Medium, TEXT);
        a.kit.glyphs.draw(c, Glyph::Down, r.right() - 21.0, r.y + r.h / 2.0 - 5.5, 11.5, MUTED);
    });
    a.hits.push((r, view, Hit::Pick(key)));
}

fn grid(a: &mut ControlApp, c: &mut Canvas) {
    let view = page_view(a);
    let (x, w) = column(a);
    let items: Vec<Remote> = a.filtered_browse().into_iter().cloned().collect();
    let kind_now = prefs::get(&a.set, "browse.kind").to_string();
    let source_now = prefs::get(&a.set, "browse.source").to_string();
    let query_now = a.text_of(BROWSE_DRAFT);
    let filtered = kind_now != "All" || source_now != SOURCES[0] || !query_now.trim().is_empty() || a.browse_searched;
    let busy = a.browse_busy;
    let err = a.browse_error.clone();

    c.scrolled(view, a.scroll.at.clamp(0.0, 12.0), 18.0, |c| {
        let mut y = view.y + 6.0 - a.scroll.at;
        let start = y;

        y = progress_banner(a, c, x, y, w, view);

        // Move filters to their own row rather than covering the search field.
        let stacked = w < 565.;
        let bar_h = if stacked { 88. } else { 48. };
        let bar_r = rect(x, y, w, bar_h);
        c.fill_round(bar_r, 13.0, CARD);
        c.stroke_round(bar_r, 13.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));

        let reg_w = (a.kit.fonts.width(&source_now, 13.0, Weight::Medium) + 46.0).clamp(124.0, 174.0);
        let cat_w = (a.kit.fonts.width(&kind_now, 13.0, Weight::Medium) + 74.0).clamp(108.0, 136.0);
        let search_btn_w = if busy { 88.0 } else { 70.0 };
        let gap = 8.0;
        let right_edge = bar_r.right() - 9.0;

        let fy = bar_r.y + if stacked { 48. } else { 8. };
        let reg_r = rect(right_edge - reg_w, fy, reg_w, 32.0);
        let cat_r = rect(reg_r.x - gap - cat_w, fy, cat_w, 32.0);
        let btn_r = rect(if stacked { right_edge } else { cat_r.x - gap } - search_btn_w, bar_r.y + 8.0, search_btn_w, 32.0);
        let input_r = rect(bar_r.x + 9.0, bar_r.y + 8.0, (btn_r.x - gap - (bar_r.x + 9.0)).max(120.0), 32.0);

        // Search box
        let on = a.typing.as_deref() == Some(BROWSE_DRAFT);
        c.fill_round(input_r, 9.0, Color(if on || over(a, input_r, view) { 0x3a000000 } else { 0x26000000 }));
        c.stroke_round(input_r, 9.0, 1.0, if on { a.kit.accent } else { Color(0x20ffffff) });
        a.kit.glyphs.draw(c, Glyph::Search, input_r.x + 9.0, input_r.y + 8.5, 15.0, MUTED);
        let mut f = a.field.clone();
        if !on {
            f.set(&query_now);
        }
        write(a, c, rect(input_r.x + 30.0, input_r.y, input_r.w - 38.0, input_r.h), &f, on, "Search by name or language", FAINT);
        a.hits.push((input_r, view, Hit::Text(BROWSE_DRAFT.into())));

        // Online search button
        let btn_hover = over(a, btn_r, view);
        c.fill_round(btn_r, 9.0, a.kit.accent.fade(if btn_hover { 0.48 } else { 0.32 }));
        a.kit.middle(c, btn_r, if busy { "Searching…" } else { "Search" }, 13.0, Weight::Medium, TEXT);
        a.hits.push((btn_r, view, Hit::Do(Do::BrowseSearch)));

        // Category & Registry dropdowns (native animated glass menus)
        dropdown(a, c, cat_r, "Type:", &kind_now, "browse.kind", view);
        dropdown(a, c, reg_r, "", &source_now, "browse.source", view);

        y += bar_h + 12.0;

        // Error banner if offline / registry unreachable.
        if let Some(e) = &err {
            let er = rect(x, y, w, 34.0);
            c.fill_round(er, 10.0, Color(0x38e5484d));
            c.stroke_round(er, 10.0, 1.0, RED.fade(0.45));
            a.kit.line(c, er.x + 12.0, er.y + 17.0, w - 24.0, e, 12.5, Weight::Medium, WARN);
            y += 44.0;
        }

        // Subheader count + Reset link
        let count_text = if a.browse_searched { format!("{} results", items.len()) } else { format!("{} curated models", items.len()) };
        a.kit.line(c, x + 4.0, y + 10.0, w - 90.0, &count_text, 12.5, Weight::Medium, MUTED);
        if filtered {
            let reset_r = rect(x + w - 76.0, y - 2.0, 72.0, 24.0);
            let hover = over(a, reset_r, view);
            c.fill_round(reset_r, 7.0, Color(if hover { 0x24ffffff } else { 0x12ffffff }));
            a.kit.middle(c, reset_r, "Reset", 12.0, Weight::Medium, if hover { TEXT } else { MUTED });
            a.hits.push((reset_r, view, Hit::Do(Do::BrowseClear)));
        }
        y += 28.0;

        if items.is_empty() {
            let empty = rect(x, y, w, 112.0);
            c.fill_round(empty, 14.0, CARD);
            c.stroke_round(empty, 14.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));
            let title = if busy { "Querying Hugging Face & registries…" } else { "No matching models" };
            let sub = if busy {
                "Looking for matching models"
            } else {
                "Try a broader keyword, switch Category/Registry above, or click Search to query online"
            };
            a.kit.middle(c, rect(empty.x + 20.0, empty.y + 22.0, empty.w - 40.0, 22.0), title, 15.0, Weight::Medium, TEXT);
            a.kit.middle(c, rect(empty.x + 20.0, empty.y + 46.0, empty.w - 40.0, 20.0), sub, 12.5, Weight::Regular, MUTED);
            if !busy {
                let sb = rect(empty.x + (empty.w - 132.0) / 2.0, empty.y + 74.0, 132.0, 28.0);
                let hover = over(a, sb, view);
                c.fill_round(sb, 8.0, a.kit.accent.fade(if hover { 0.45 } else { 0.28 }));
                a.kit.middle(c, sb, "Search online", 12.5, Weight::Medium, TEXT);
                a.hits.push((sb, view, Hit::Do(Do::BrowseSearch)));
            }
            y += empty.h + 14.0;
        } else {
            for (i, rm) in items.iter().enumerate() {
                let cr = rect(x, y + i as f32 * (CARD_H + CARD_GAP), w, CARD_H);
                if cr.bottom() >= view.y - 40.0 && cr.y <= view.bottom() + 40.0 {
                    draw_card(a, c, rm, cr, view);
                }
            }
            let rows = items.len();
            y += rows as f32 * (CARD_H + CARD_GAP) + 8.0;
        }

        a.total = y - start + 14.0;
    });

    let most = (a.total - view.h).max(0.0);
    if a.scroll.to > most {
        a.scroll.to = most;
        a.dirty = true;
    }
    bar(a, c, Scrolls::Page, a.panel.right() - 9.0, view, a.scroll.at, a.total);
}

fn draw_card(a: &mut ControlApp, c: &mut Canvas, rm: &Remote, r: Rect, view: Rect) {
    let (glyph, _, _, category) = kind_style(&rm.kind);
    let here = a.is_model_installed(&rm.kind, &rm.id);
    let hover = over(a, r, view);
    c.fill_round(r, 10., if hover { CARD.mix(Color::WHITE, 0.06) } else { CARD });
    a.hits.push((r, view, Hit::Do(Do::BrowseOpen(rm.kind.clone(), rm.id.clone()))));
    a.kit.glyphs.draw(c, glyph, r.x + 17., r.y + 24., 20., a.kit.accent);
    let x = r.x + 52.;
    let room = r.w - 230.;
    a.kit.line(c, x, r.y + 23., room, &rm.name, 14., Weight::Medium, TEXT);
    let lang = if rm.languages.is_empty() || rm.languages.iter().all(|l| rm.name.contains(l)) {
        rm.source.to_owned()
    } else {
        rm.languages.join(", ")
    };
    a.kit.line(c, x, r.y + 45., room, &format!("{category}  ·  {lang}"), 12.5, Weight::Regular, MUTED);
    let size = if rm.size > 0 { files::size(rm.size) } else { "Size unknown".into() };
    a.kit.right(c, r.right() - 102., r.y + 34., 85., &size, 12., Weight::Regular, MUTED);
    let get = rect(r.right() - 90., r.y + 19., 76., 30.);
    if !here {
        c.fill_round(get, 8., a.kit.accent.fade(if over(a, get, view) { 0.42 } else { 0.24 }));
        a.hits.push((get, view, Hit::Do(Do::GetRemote(rm.kind.clone(), rm.id.clone()))));
    }
    a.kit.middle(c, get, if here { "Installed" } else { "Install" }, 12.5, Weight::Medium, if here { MUTED } else { TEXT });
}

fn detail(a: &mut ControlApp, c: &mut Canvas, rm: &Remote) {
    let view = page_view(a);
    let (x, w) = column(a);
    let (glyph, tint, _, kind_full) = kind_style(&rm.kind);
    let here = a.is_model_installed(&rm.kind, &rm.id) || rm.is_here();

    c.scrolled(view, a.scroll.at.clamp(0.0, 12.0), 18.0, |c| {
        let mut y = view.y + 6.0 - a.scroll.at;
        let start = y;

        // 1. Breadcrumb bar: Back + Open on Registry + Copy repo
        let back_r = rect(x, y, 160.0, 30.0);
        let bh = over(a, back_r, view);
        c.fill_round(back_r, 8.0, Color(if bh { 0x26ffffff } else { 0x16ffffff }));
        a.kit.glyphs.draw(c, Glyph::Back, back_r.x + 8.0, back_r.y + 8.0, 14.0, TEXT);
        a.kit.line(c, back_r.x + 26.0, back_r.y + 15.0, 126.0, "Back to Discover", 12.5, Weight::Medium, TEXT);
        a.hits.push((back_r, view, Hit::Do(Do::BrowseBack)));

        let open_label = format!("Open on {}", rm.source);
        let open_w = a.kit.fonts.width(&open_label, 12.5, Weight::Medium) + 34.0;
        let open_r = rect(x + w - open_w, y, open_w, 30.0);
        let oh = over(a, open_r, view);
        c.fill_round(open_r, 8.0, Color(if oh { 0x26ffffff } else { 0x16ffffff }));
        a.kit.glyphs.draw(c, Glyph::Open, open_r.x + 9.0, open_r.y + 8.0, 14.0, MUTED);
        a.kit.line(c, open_r.x + 27.0, open_r.y + 15.0, open_w - 30.0, &open_label, 12.5, Weight::Medium, TEXT);
        a.hits.push((open_r, view, Hit::Do(Do::Open(rm.url.clone()))));

        let copy_w = 104.0;
        let copy_r = rect(open_r.x - 8.0 - copy_w, y, copy_w, 30.0);
        let ch = over(a, copy_r, view);
        c.fill_round(copy_r, 8.0, Color(if ch { 0x26ffffff } else { 0x16ffffff }));
        a.kit.glyphs.draw(c, Glyph::Copy, copy_r.x + 9.0, copy_r.y + 8.0, 14.0, MUTED);
        a.kit.line(c, copy_r.x + 27.0, copy_r.y + 15.0, 72.0, "Copy repo", 12.5, Weight::Medium, TEXT);
        a.hits.push((copy_r, view, Hit::Do(Do::Copy(rm.repo.clone()))));

        y += 42.0;
        y = progress_banner(a, c, x, y, w, view);

        // 2. Hero Header Card
        let hero_h = 106.0;
        let hero = rect(x, y, w, hero_h);
        c.fill_round(hero, 15.0, CARD);
        c.stroke_round(hero, 15.0, 1.0, Fill::Down(tint.fade(0.32), Color(0x0affffff)));

        let badge = rect(hero.x + 18.0, hero.y + 22.0, 62.0, 62.0);
        c.fill_round(badge, 15.0, tint.fade(0.22));
        c.stroke_round(badge, 15.0, 1.0, tint.fade(0.4));
        a.kit.glyphs.center(c, glyph, badge, 30.0, tint);

        let cta_w = if here { 170.0 } else { 142.0 };
        let tx = badge.right() + 18.0;
        let troom = (hero.right() - cta_w - tx - 22.0).max(160.0);
        a.kit.line(c, tx, hero.y + 34.0, troom, &rm.name, 18.5, Weight::Bold, TEXT);
        a.kit.line(c, tx, hero.y + 56.0, troom, &format!("{} · {}", rm.source, rm.repo), 13.0, Weight::Regular, MUTED);

        // Badges under repo
        let mut bx = tx;
        let by = hero.y + 70.0;
        if rm.curated {
            let vw = a.kit.fonts.width("Curated", 11.5, Weight::Medium) + 16.0;
            let vr = rect(bx, by, vw, 20.0);
            c.fill_round(vr, 6.0, Color::rgb(0x2f9e5b).fade(0.28));
            a.kit.middle(c, vr, "Curated", 11.5, Weight::Medium, Color::rgb(0x8be9b2));
            bx += vw + 6.0;
        }
        let lw = a.kit.fonts.width(&rm.license, 11.5, Weight::Medium) + 16.0;
        let lr = rect(bx, by, lw, 20.0);
        c.fill_round(lr, 6.0, Color(0x16ffffff));
        a.kit.middle(c, lr, &rm.license, 11.5, Weight::Medium, MUTED);

        // Primary CTA button on the right
        if here {
            let rem_r = rect(hero.right() - 92.0, hero.y + 37.0, 74.0, 32.0);
            let rh = over(a, rem_r, view);
            c.fill_round(rem_r, 9.0, RED.fade(if rh { 0.34 } else { 0.22 }));
            a.kit.middle(c, rem_r, "Remove", 13.0, Weight::Medium, RED.mix(Color::WHITE, 0.35));
            a.hits.push((
                rem_r,
                view,
                Hit::Do(Do::Ask(format!("Remove {}?", rm.name), "Remove", Box::new(Do::DropModel(rm.kind.clone(), rm.id.clone())))),
            ));

            let inst_r = rect(rem_r.x - 84.0, hero.y + 37.0, 76.0, 32.0);
            c.fill_round(inst_r, 9.0, Color::rgb(0x2f9e5b).fade(0.24));
            a.kit.middle(c, inst_r, "Installed", 13.0, Weight::Medium, Color::rgb(0x8be9b2));
        } else {
            let label = if rm.size > 0 { format!("Install · {}", files::size(rm.size)) } else { "Install model".into() };
            let bw = (a.kit.fonts.width(&label, 13.0, Weight::Medium) + 30.0).clamp(112.0, 176.0);
            let get_r = rect(hero.right() - 18.0 - bw, hero.y + 36.0, bw, 34.0);
            let gh = over(a, get_r, view);
            c.fill_round(get_r, 10.0, a.kit.accent.mix(Color::WHITE, if gh { 0.12 } else { 0.0 }));
            a.kit.middle(c, get_r, &label, 13.0, Weight::Medium, Color::WHITE);
            a.hits.push((get_r, view, Hit::Do(Do::GetRemote(rm.kind.clone(), rm.id.clone()))));
        }
        y += hero_h + 14.0;

        // 3. 4-Column Specs Strip
        let specs = [
            ("CATEGORY", kind_full.to_string()),
            ("REGISTRY", rm.source.to_string()),
            ("SIZE", if rm.size > 0 { files::size(rm.size) } else { "Auto-resolved".into() }),
            ("RUNTIME", rm.runtime.clone()),
        ];
        let sg = 10.0;
        let sw = (w - sg * 3.0) / 4.0;
        for (i, (k, v)) in specs.iter().enumerate() {
            let sr = rect(x + i as f32 * (sw + sg), y, sw, 58.0);
            c.fill_round(sr, 12.0, CARD);
            c.stroke_round(sr, 12.0, 1.0, Fill::Down(Color(0x1affffff), Color(0x0affffff)));
            a.kit.line(c, sr.x + 12.0, sr.y + 20.0, sw - 24.0, k, 10.5, Weight::Medium, FAINT);
            a.kit.line(c, sr.x + 12.0, sr.y + 40.0, sw - 24.0, v, 13.5, Weight::Medium, TEXT);
        }
        y += 72.0;

        // 4. Overview & Supported Languages Card
        let overview = if !rm.details.is_empty() { &rm.details } else { &rm.about };
        let desc_lines = a.kit.fonts.wrap(overview, 13.0, Weight::Regular, w - 36.0, 6);
        let languages = a.kit.fonts.wrap(&rm.languages.join(", "), 13., Weight::Regular, w - 36., usize::MAX);
        let lang_h = if rm.languages.is_empty() { 0.0 } else { 36.0 + languages.len() as f32 * 19. };
        let about_h = 46.0 + desc_lines.len() as f32 * 19.0 + lang_h;
        let about_r = rect(x, y, w, about_h);
        c.fill_round(about_r, 14.0, CARD);
        c.stroke_round(about_r, 14.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));
        a.kit.line(c, about_r.x + 18.0, about_r.y + 24.0, w - 36.0, "Overview", 14.0, Weight::Medium, TEXT);
        let mut dy = about_r.y + 46.0;
        for line in &desc_lines {
            a.kit.line(c, about_r.x + 18.0, dy, w - 36.0, line, 13.0, Weight::Regular, MUTED);
            dy += 19.0;
        }
        if !rm.languages.is_empty() {
            dy += 8.0;
            a.kit.line(c, about_r.x + 18.0, dy, w - 36.0, "Supported languages", 12.0, Weight::Medium, FAINT);
            dy += 14.0;
            for line in languages {
                dy += 19.;
                a.kit.line(c, about_r.x + 18., dy - 10., w - 36., &line, 13., Weight::Regular, TEXT);
            }
        }
        y += about_h + 14.0;

        // 5. Compatibility, Zeph Usage & Files Card
        let used_lines = a.kit.fonts.wrap(rm.used_in(), 13.0, Weight::Regular, w - 36.0, 3);
        let file_rows = rm.direct_files.len();
        let compat_h = 92.0 + used_lines.len() as f32 * 18.0 + if file_rows > 0 { 28.0 + file_rows as f32 * 22.0 } else { 0.0 };
        let compat_r = rect(x, y, w, compat_h);
        c.fill_round(compat_r, 14.0, CARD);
        c.stroke_round(compat_r, 14.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));
        a.kit.line(c, compat_r.x + 18.0, compat_r.y + 24.0, w - 36.0, "Where it works in Zeph", 14.0, Weight::Medium, TEXT);
        let mut cy = compat_r.y + 46.0;
        for line in &used_lines {
            a.kit.line(c, compat_r.x + 18.0, cy, w - 36.0, line, 13.0, Weight::Regular, MUTED);
            cy += 18.0;
        }
        cy += 8.0;
        a.kit.line(
            c,
            compat_r.x + 18.0,
            cy,
            w - 36.0,
            "Files are checked during installation. Community uploads are not endorsed by Zeph.",
            12.2,
            Weight::Regular,
            Color::rgb(0x8be9b2),
        );
        if file_rows > 0 {
            cy += 24.0;
            a.kit.line(c, compat_r.x + 18.0, cy, w - 36.0, "Included files", 12.0, Weight::Medium, FAINT);
            cy += 18.0;
            for f in &rm.direct_files {
                a.kit.line(c, compat_r.x + 24.0, cy, w - 150.0, &f.target, 12.5, Weight::Regular, TEXT);
                if f.size > 0 {
                    let s = files::size(f.size);
                    a.kit.right(c, compat_r.right() - 18.0, cy, 100.0, &s, 12.0, Weight::Regular, FAINT);
                }
                cy += 22.0;
            }
        }
        y += compat_h + 14.0;

        a.total = y - start + 14.0;
    });

    let most = (a.total - view.h).max(0.0);
    if a.scroll.to > most {
        a.scroll.to = most;
        a.dirty = true;
    }
    bar(a, c, Scrolls::Page, a.panel.right() - 9.0, view, a.scroll.at, a.total);
}
