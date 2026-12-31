//! A file that is looked at closely, beside the list or in front of it.

use super::STRIP;
use crate::item::{Act, Icon, What};
use crate::launcher::viewer::{Kind, Look, TRACK, Viewer};
use crate::launcher::{App, Hit};
use crate::ui::art::{does, over};
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, HOVER, MUTED, TEXT};
use engine::mime;
use paint::canvas::{Canvas, Color, Rect, rect};
use paint::text::Weight;

/// On a picture beside the list: that there is more to it.
pub fn sign(a: &mut App, c: &mut Canvas, path: &str, r: Rect) {
    if mime::of(path).starts_with("video/") {
        let (x, y) = r.center();
        let b = rect(x - 21.0, y - 21.0, 42.0, 42.0);
        c.fill_round(b, 21.0, Color(0x8c000000));
        c.stroke_round(b, 21.0, 1.0, Color(0x30ffffff));
        a.kit.glyphs.center(c, Glyph::Play, b, 20.0, TEXT);
    } else if over(a, r) && r.w > 60.0 && r.h > 50.0 {
        let b = rect(r.right() - 32.0, r.y + 6.0, 26.0, 26.0);
        c.fill_round(b, 13.0, Color(0x8c000000));
        a.kit.glyphs.center(c, Glyph::Maximize, b, 13.0, TEXT);
    }
}

pub fn draw(a: &mut App, c: &mut Canvas, body: Rect) {
    let Some(v) = a.viewer.take() else { return };
    let k = v.grow.at;
    let strip = rect(body.x, body.bottom() - STRIP, body.w, STRIP);
    if v.large {
        // Only the panel itself is left of what was drawn before.
        a.pointer.hits.truncate(1);
        a.pointer.doings.clear();
        a.pointer.hits.push((body, Hit::Beside));
        a.pointer.hits.push((strip, Hit::Solid));
    }
    c.clipped(body, |c| {
        if k > 0.0 {
            let up = 40.0;
            c.faded(k, |c| c.fill_round(rect(body.x, body.y - up, body.w, body.h + up), a.skin.radius, Color(0x38000000)));
        }
        let f = v.frame.now();
        let round = 9.0 - 3.0 * k;
        if v.has_picture() {
            c.shadow(f, round, 14.0, 4.0, Color(0x60000000));
        }
        if !v.has_picture() && v.cannot {
            let (x, y) = f.center();
            a.kit.icon(c, &Icon::Theme(mime::icons_of(&v.path)), rect(x - 48.0, y - 48.0, 96.0, 96.0));
        }
        for (p, r) in v.layers() {
            c.picture_in(&p, r, f, round);
        }
        if v.has_picture() {
            c.stroke_round(f, round, 1.0, Color(0x20ffffff));
        }
        a.pointer.hits.push((f, Hit::Photo));
        if k > 0.0 {
            c.faded(k, |c| controls(a, c, &v, strip));
        }
    });
    a.viewer = Some(v);
}

/// What it is called. A copied picture has no name worth reading.
fn name(a: &App, v: &Viewer) -> String {
    match a.list.rows.get(a.list.sel) {
        Some(r) if matches!(r.what, What::Clip(_)) => r.title.clone(),
        _ => v.path.rsplit('/').next().unwrap_or_default().to_string(),
    }
}

fn button(a: &mut App, c: &mut Canvas, x: f32, y: f32, g: Glyph, act: Look, on: bool) {
    let r = rect(x, y - 14.0, 28.0, 28.0);
    let lit = on && over(a, r);
    if lit {
        c.fill_round(r, 7.0, HOVER);
    }
    a.kit.glyphs.center(c, g, r, 15.0, if lit { TEXT } else if on { MUTED } else { FAINT });
    if on {
        does(a, r, Act::Viewer(act));
    }
}

fn time(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn controls(a: &mut App, c: &mut Canvas, v: &Viewer, r: Rect) {
    let y = r.y + r.h / 2.0;
    let (cx, _) = r.center();

    // How large, on the right.
    let mut x = r.right() - 14.0 - 28.0;
    button(a, c, x, y, Glyph::Restore, Look::Close, true);
    x -= 28.0;
    button(a, c, x, y, Glyph::Plus, Look::Zoom(1.4), true);
    let wide = 46.0;
    x -= wide;
    let p = rect(x, y - 14.0, wide, 28.0);
    a.kit.middle(c, p, &format!("{}%", v.percent()), 12.0, Weight::Regular, if over(a, p) { TEXT } else { MUTED });
    does(a, p, Act::Viewer(Look::Fit));
    x -= 28.0;
    button(a, c, x, y, Glyph::Minimize, Look::Zoom(1.0 / 1.4), v.close_up());

    // Where in it, in the middle.
    let about = v.about.clone().unwrap_or_default();
    let mut left = cx - 40.0;
    if v.pages() > 1 {
        let n = format!("{} / {}", v.page + 1, v.pages());
        let w = a.kit.fonts.width(&n, 12.5, Weight::Regular) + 16.0;
        a.kit.middle(c, rect(cx - w / 2.0, y - 14.0, w, 28.0), &n, 12.5, Weight::Regular, MUTED);
        button(a, c, cx - w / 2.0 - 28.0, y, Glyph::Back, Look::Page(-1), v.page > 0);
        button(a, c, cx + w / 2.0, y, Glyph::Right, Look::Page(1), v.page + 1 < v.pages());
        left = cx - w / 2.0 - 40.0;
    } else if about.film {
        let g = if v.playing { Glyph::Pause } else { Glyph::Play };
        if about.length > 0.0 {
            let line = rect(cx - 110.0, y - 2.0, 250.0, 4.0);
            let k = (v.at / about.length).clamp(0.0, 1.0) as f32;
            let hot = line.inset(-TRACK);
            c.fill_round(line, 2.0, Color(0x30ffffff));
            c.fill_round(rect(line.x, line.y, (line.w * k).max(4.0), line.h), 2.0, a.kit.accent);
            if over(a, hot) {
                c.fill_round(rect(line.x + line.w * k - 5.0, y - 5.0, 10.0, 10.0), 5.0, TEXT);
            }
            a.pointer.hits.push((hot, Hit::Track));
            a.kit.right(c, line.x - 10.0, y + 0.5, 60.0, &time(v.at), 11.5, Weight::Regular, MUTED);
            a.kit.line(c, line.right() + 10.0, y + 0.5, 60.0, &time(about.length), 11.5, Weight::Regular, FAINT);
            left = line.x - 88.0;
            button(a, c, left, y, g, Look::Play, true);
        } else {
            button(a, c, cx - 14.0, y, g, Look::Play, true);
        }
    }

    // What it is, on the left.
    let at = r.x + 18.0;
    let room = left - at - 10.0;
    let note = match about.size {
        _ if v.cannot => "It cannot be shown here. Enter opens it.".to_string(),
        _ if v.kind == Kind::Film && v.about.is_some() && !about.film => "It cannot be played here. Enter opens it.".to_string(),
        Some((w, h)) if v.kind != Kind::Pages => format!("{w:.0} × {h:.0}"),
        _ => String::new(),
    };
    let wide = a.kit.line(c, at, y, room, &name(a, v), 13.0, Weight::Bold, TEXT);
    let rest = room - wide - 10.0;
    // Half a size says nothing.
    let least = if note.ends_with('.') { 50.0 } else { a.kit.fonts.width(&note, 11.5, Weight::Regular) };
    if !note.is_empty() && rest >= least {
        a.kit.line(c, at + wide + 10.0, y + 0.5, rest, &note, 11.5, Weight::Regular, FAINT);
    }
}

