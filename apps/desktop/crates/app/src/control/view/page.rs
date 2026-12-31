//! A page: how tall its rows are, and drawing those in sight.

use super::{PAD, WARN, bar, column, page_view};
use super::below::{ANYWHERE, CARDS, CARD_H, CHART, GRID, INSIDE, SCREEN, THEME_H, below};
use super::controls::{LISTEN, TEXT_FIELD, button, button_width, control, keys_width, listening, segments, undo};
use crate::control::{Anywhere, Below, Control, ControlApp, Found, Nav, Row, Scrolls};
use crate::item::Icon;
use crate::prefs::{self, Kind};
use crate::ui::kit::{CARD, FAINT, LINE, MUTED, TEXT};
use crate::ui::skin;
use host::keys as shortcuts;
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::text::Weight;

struct Laid {
    notes: Vec<String>,
    warns: Vec<String>,
    /// Without what is below.
    head: f32,
    below: f32,
}

/// The rows of names below a list, and how high they are together.
pub(super) fn flow(a: &mut ControlApp, names: &[String], w: f32) -> (Vec<Rect>, f32) {
    let (mut x, mut y, mut v) = (0.0, 0.0, Vec::new());
    for n in names {
        let wide = a.kit.fonts.width(n, 12.5, Weight::Medium) + 24.0;
        if x + wide > w && x > 0.0 {
            (x, y) = (0.0, y + 32.0);
        }
        v.push(rect(x, y, wide, 26.0));
        x += wide + 6.0;
    }
    (v, y + 26.0)
}

/// The width of what stands at the right of a row.
fn right_width(a: &mut ControlApp, r: &Row) -> f32 {
    let mut w = match &r.control {
        Control::None => 0.0,
        Control::Switch(_) | Control::Turn(..) => 42.0,
        Control::Text(..) => TEXT_FIELD,
        Control::Value(t) => a.kit.fonts.width(t, 14.0, Weight::Medium),
        Control::Keys(k) => keys_width(a, k),
        Control::Key(id, _) if listening(a, id).is_some() => LISTEN,
        Control::Key(_, k) => k.map_or(0.0, |k| keys_width(a, &shortcuts::name(k))),
        Control::Heads(far) => INSIDE + if *far { ANYWHERE } else { 0.0 },
        Control::Both(_, any) => INSIDE + if matches!(any, Anywhere::Not) { 0.0 } else { ANYWHERE },
        Control::Pick(p) => match p.kind {
            Kind::Choice(_) | Kind::Found(_) => match segments(a, p) {
                Some(v) => v.iter().sum::<f32>() + 4.0,
                None => a.kit.fonts.width(prefs::get(&a.set, p.key), 13.5, Weight::Medium) + 42.0,
            },
            _ => 0.0,
        },
    };
    for b in &r.buttons {
        w += button_width(a, b) + if w > 0.0 { 8.0 } else { 0.0 };
    }
    w
}

fn lay(a: &mut ControlApp, r: &Row, w: f32) -> Laid {
    let inner = w - PAD * 2.0;
    let right = right_width(a, r);
    let left = if r.icon.is_some() { 38.0 } else { 0.0 };
    let room = inner - left - if right > 0.0 { right + 20.0 } else { 0.0 };
    let screen = if matches!(r.below, Below::Places) { SCREEN.1 + 18.0 } else { 0.0 };
    let notes = if r.note.is_empty() { Vec::new() } else { a.kit.fonts.wrap(&r.note, 12.5, Weight::Regular, room, 4) };
    let warns = if r.warn.is_empty() { Vec::new() } else { a.kit.fonts.wrap(&r.warn, 12.5, Weight::Regular, room, 4) };
    let lines = notes.len() + warns.len();
    // The rows of the two columns are closer together than settings.
    let head = match (&r.control, &r.below) {
        (_, Below::Grid(_)) => 0.0,
        (Control::Heads(_), _) => 34.0,
        (Control::Both(..), _) if lines == 0 => 38.0,
        _ if lines == 0 => 46.0,
        _ => 38.0 + lines as f32 * 17.0,
    };
    let below = match &r.below {
        Below::None => 0.0,
        Below::Styles | Below::Layouts => CARD_H + 38.0,
        Below::Themes => skin::THEME_NAMES.len().div_ceil(CARDS) as f32 * (THEME_H + 32.0) + 8.0,
        Below::Accents => prefs::ACCENTS.len().div_ceil(CARDS) as f32 * 30.0 + 12.0,
        Below::Places => screen,
        Below::Many(_, names) => flow(a, names, inner).1 + 16.0,
        Below::Lines(v) => v.len() as f32 * 20.0 + 14.0,
        Below::Bar(..) => 14.0,
        Below::Chart(..) => CHART + 14.0,
        Below::Parts(v) => 22.0 + v.len().div_ceil(3) as f32 * 22.0 + 10.0,
        Below::Grid(v) => v.len().div_ceil(2) as f32 * GRID + 8.0,
    };
    Laid { notes, warns, head, below }
}

pub(super) fn page(a: &mut ControlApp, c: &mut Canvas) {
    let view = page_view(a);
    let groups = a.groups();
    // What was picked from a search is marked where it stands.
    let chosen = a.chosen.clone();
    let mut marked = None;
    let asleep = a.sleeping();
    let (x, w) = column(a);
    c.scrolled(view, a.scroll.at.clamp(0.0, 12.0), 18.0, |c| {
        let mut y = view.y + 6.0 - a.scroll.at;
        let start = y;
        for g in &groups {
            if !g.title.is_empty() {
                a.kit.line(c, x + 4.0, y + 10.0, w, &g.title, 13.0, Weight::Medium, MUTED);
                y += 26.0;
            }
            let laid: Vec<Laid> = g.rows.iter().map(|r| lay(a, r, w)).collect();
            let h: f32 = laid.iter().map(|l| l.head + l.below).sum();
            let card = rect(x, y, w, h);
            let hits = a.hits.len();
            c.faded(if asleep { 0.4 } else { 1.0 }, |c| {
                c.fill_round(card, 13.0, CARD);
                c.stroke_round(card, 13.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));
                for (i, (r, l)) in g.rows.iter().zip(&laid).enumerate() {
                    if i > 0 {
                        c.fill_rect(rect(x + PAD, y, w - PAD * 2.0, 1.0), LINE);
                    }
                    let b = rect(x, y, w, l.head + l.below);
                    if marked.is_none() {
                        marked = chosen.as_ref().and_then(|f| mark(f, a.at, r, l, b));
                        if let Some(m) = marked {
                            c.fill_round(m, 9.0, a.kit.accent.fade(0.2));
                        }
                    }
                    row(a, c, r, l, b, view);
                    y += l.head + l.below;
                }
            });
            // What is asleep can be read, but not changed.
            if asleep {
                a.hits.truncate(hits);
            }
            y += 18.0;
        }
        a.total = y - start + 14.0;
        // Come to it, leaving some of what stands before it in sight.
        if std::mem::take(&mut a.seek) {
            if let Some(m) = marked {
                let to = (m.y - start - view.h * 0.3).clamp(0.0, (a.total - view.h).max(0.0));
                if a.animate { a.scroll.to = to } else { a.scroll.jump(to) }
                a.dirty = true;
            }
        }
    });
    let most = (a.total - view.h).max(0.0);
    if a.scroll.to > most {
        a.scroll.to = most;
        a.dirty = true;
    }
    bar(a, c, Scrolls::Page, a.panel.right() - 9.0, view, a.scroll.at, a.total);
}

/// Where in this row the chosen result stands, if it does.
fn mark(f: &Found, at: Nav, r: &Row, l: &Laid, b: Rect) -> Option<Rect> {
    match f {
        Found::Row(n, title) if *n == at && *title == r.title => Some(rect(b.x + 5.0, b.y + 4.0, b.w - 10.0, b.h - 8.0)),
        Found::Key(n, name, keys) if *n == at => {
            let Below::Grid(v) = &r.below else { return None };
            let i = v.iter().position(|k| k.0 == name && k.1 == keys)?;
            let c = cell(rect(b.x + PAD, b.y + l.head, b.w - PAD * 2.0, l.below), v.len(), i);
            Some(rect(c.x - 8.0, c.y + 2.0, c.w + 16.0, c.h - 4.0))
        }
        _ => None,
    }
}

/// Where one of a table of keys stands: two columns, filled downwards.
pub(super) fn cell(b: Rect, n: usize, i: usize) -> Rect {
    let half = n.div_ceil(2);
    let gap = 36.0;
    let w = (b.w - gap) / 2.0;
    rect(b.x + (i / half) as f32 * (w + gap), b.y + 4.0 + (i % half) as f32 * GRID, w, GRID)
}

fn row(a: &mut ControlApp, c: &mut Canvas, r: &Row, l: &Laid, b: Rect, view: Rect) {
    let mid = b.y + l.head / 2.0;
    let mut x = b.x + PAD;
    if let Some(i) = &r.icon {
        let s = if matches!(i, Icon::Line(..)) { 22.0 } else { 28.0 };
        let at = rect(x + (28.0 - s) / 2.0 - 3.0, mid - s / 2.0, s, s);
        match &r.picture {
            Some(p) => c.picture(p, at, 5.0),
            None => a.kit.icon(c, i, at),
        }
        x += 38.0;
    }
    let mut right = b.right() - PAD;
    for t in r.buttons.iter().rev() {
        let w = button_width(a, t);
        right -= w;
        button(a, c, rect(right, mid - 14.0, w, 28.0), t, view);
        right -= 8.0;
    }
    right = control(a, c, r, right, mid, view);
    let room = (right - x - 12.0).max(40.0);
    let lines = l.notes.len() + l.warns.len();
    let mut y = if lines == 0 { mid } else { b.y + 20.0 };
    let (size, color) = if matches!(r.control, Control::Heads(_)) { (12.5, FAINT) } else { (14.0, TEXT) };
    let wide = a.kit.line(c, x, y, if r.reset.is_some() { room - 26.0 } else { room }, &r.title, size, Weight::Medium, color);
    if !r.tag.is_empty() {
        let w = a.kit.fonts.width(r.tag, 11.0, Weight::Medium) + 14.0;
        let t = rect(x + wide + 10.0, y - 9.0, w, 18.0);
        c.fill_round(t, 9.0, a.kit.accent.fade(0.28));
        a.kit.middle(c, t, r.tag, 11.0, Weight::Medium, a.kit.accent.mix(Color::WHITE, 0.55));
    }
    if let Some(d) = &r.reset {
        undo(a, c, x + wide, y, d.clone(), view);
    }
    y += 19.0;
    for (t, color) in l.notes.iter().map(|t| (t, MUTED)).chain(l.warns.iter().map(|t| (t, WARN))) {
        a.kit.line(c, x, y, b.w, t, 12.5, Weight::Regular, color);
        y += 17.0;
    }
    below(a, c, r, rect(b.x + PAD, b.y + l.head, b.w - PAD * 2.0, l.below), view);
}

/// Where the picture of a choice stands.
pub(super) fn card(b: Rect, i: usize, h: f32) -> Rect {
    let w = (b.w - (CARDS - 1) as f32 * 10.0) / CARDS as f32;
    rect(b.x + (i % CARDS) as f32 * (w + 10.0), b.y + 2.0 + (i / CARDS) as f32 * (h + 32.0), w, h)
}
