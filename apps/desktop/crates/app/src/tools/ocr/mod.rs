//! Standalone OCR tool: read text from files, pasted images/files, or a
//! cropped capture of the current screen, with interactive text selection and
//! quick actions (copy, translate, define, web search, library).

pub mod acts;
pub mod canvas;
pub mod help;
pub mod list;
pub mod panel;
mod state;
pub use state::State;

use crate::control::{ControlApp, Group};
use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Mode};
use crate::launcher::rows::List;
use crate::launcher::{App, Hit};
use crate::load::Heap;
use crate::prefs::Kind::*;
use crate::prefs::{Pref, prefs};
use crate::tools::Tool;
use crate::ui::glyphs::Glyph;
use host::{Host, Key, Mods};
use paint::canvas::{Canvas, Color};

pub const ABOUT: About = About {
    mode: Mode::Ocr,
    name: "OCR",
    words: "scan read recognize text picture screenshot lens crop",
    glyph: Glyph::Scan,
    color: Color::rgb(0x34d399),
    key: 'r',
    hint: "Pick a file, paste an image (Ctrl+V), or capture screen",
    what: "Read and select text from images, files or the screen",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "ocr.words" "Keywords" "Typed before a space on the first page" Text("r, ocr, scan, read"), "r, ocr, scan, read, recognize";
    "ocr.models" "OCR models" "Downloaded OCR models used by the OCR tool" Text(""), "";
};

pub struct Ocr;

impl Tool for Ocr {
    fn about(&self) -> &'static About {
        &ABOUT
    }

    fn prefs(&self) -> &'static [Pref] {
        PREFS
    }

    fn page(&self) -> &'static Page {
        &help::PAGE
    }

    fn scenes(&self) -> &'static [Scene] {
        help::SCENES
    }

    fn rows(&self, a: &App, q: &str) -> List {
        list::rows(a, q)
    }

    fn resumes(&self) -> bool {
        true
    }

    fn draw(&self, a: &mut App, c: &mut Canvas) -> bool {
        canvas::draw(a, c)
    }

    fn wheel(&self, a: &mut App, _: (f32, f32), dy: f32, _: bool) -> bool {
        if !a.tools.ocr.reading() {
            return false;
        }
        a.tools.ocr.doc.scroll(dy);
        a.dirty = true;
        true
    }
    fn dragged(&self, a: &mut App, hit: &Hit, from: (f32, f32), to: (f32, f32)) {
        if *hit == Hit::OcrCanvas {
            canvas::dragged(a, from, to);
        }
    }

    fn chord(&self, a: &mut App, letter: char, mods: Mods) -> bool {
        if a.mode != Mode::Ocr || mods.shift {
            return false;
        }
        match letter {
            'v' => {
                acts::paste(a);
                true
            }
            'a' if a.tools.ocr.has_canvas() => {
                a.tools.ocr.select_all();
                a.dirty = true;
                true
            }
            _ => false,
        }
    }

    fn key(&self, a: &mut App, key: Key, letter: char, mods: Mods, host: &mut dyn Host) -> bool {
        canvas::key(a, key, letter, mods, host)
    }

    fn forget(&self, a: &mut App) {
        a.tools.ocr.clear();
    }

    fn settings(&self, s: &ControlApp) -> Vec<Group> {
        s.tool_models(crate::models::OCR_MODELS, "Models", true)
    }

    fn bytes(&self, a: &App) -> usize {
        let s = &a.tools.ocr;
        let pic = |p: &Option<std::rc::Rc<paint::Picture>>| p.as_ref().map_or(0, |p| p.px.len() * 4);
        let shared = matches!((&s.source,&s.image),(Some(a),Some(b)) if std::rc::Rc::ptr_eq(a,b));
        pic(&s.source) + if shared { 0 } else { pic(&s.image) } + s.full_text.heap() + s.doc.bytes()
    }
}
