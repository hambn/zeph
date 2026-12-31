//! Capture controls stay separate from the transcript and its actions.
use super::{
    acts::{self, SttAct},
    state::fmt_time,
};
use crate::{
    item::{Act, action},
    launcher::{App, Hit, view::PAGE},
    ui::{
        glyphs::Glyph,
        kit::{CARD, MUTED, TEXT},
        result::{actions, button},
    },
};
use host::{Host, Key, Mods};
use paint::{
    canvas::{Canvas, Color, rect},
    text::Weight,
};

pub fn draw(a: &mut App, c: &mut Canvas) -> bool {
    let live = a.tools.stt.loading || a.tools.stt.listening;
    let ready = !a.tools.stt.downloaded.is_empty();
    let stage = rect(PAGE.x, PAGE.y + 46., PAGE.w, PAGE.h - 90.);
    c.fill_round(stage, 12., CARD);
    a.pointer.hits.push((stage, Hit::SttStage));
    let source = if a.tools.stt.dictating {
        "Microphone · stop to copy".into()
    } else {
        a.tools.stt.active_source().map_or("Choose input", |s| &s.name).to_owned()
    };
    if live {
        let status = if a.tools.stt.finishing {
            "Finishing…"
        } else if a.tools.stt.loading {
            "Loading…"
        } else {
            "Listening"
        };
        let time = fmt_time(a.tools.stt.elapsed_secs * 1000);
        c.fill_round(rect(PAGE.x + 10., PAGE.y + 12., 9., 9.), 5., Color::rgb(0xe5484d));
        a.kit.line(c, PAGE.x + 30., PAGE.y + 16., 490., &format!("{time}   {status}  ·  {source}"), 13., Weight::Medium, TEXT);
        for (i, &v) in a.tools.stt.levels.iter().enumerate() {
            let h = (v * 22.).clamp(2., 22.);
            c.fill_round(rect(PAGE.right() - 266. + i as f32 * 5., PAGE.y + 16. - h / 2., 3., h), 1.5, a.kit.accent);
        }
        if !a.tools.stt.finishing {
            button(a, c, rect(PAGE.right() - 100., PAGE.y, 100., 32.), Glyph::Close, "Stop", Act::Stt(SttAct::StopRecord), true);
        }
    } else if ready {
        let mut sources: Vec<_> = a
            .tools
            .stt
            .sources
            .iter()
            .map(|s| action(Glyph::Mic, format!("{} · {}", s.name, s.detail), "", Act::Stt(SttAct::SelectSource(s.id.clone()))))
            .collect();
        sources.push(action(Glyph::Restart, "Refresh inputs", "", Act::Stt(SttAct::RefreshSources)));
        button(a, c, rect(PAGE.x, PAGE.y, 285., 32.), Glyph::Down, &source, Act::Menu(sources), false);
        let langs: Vec<_> = a
            .tools
            .stt
            .langs
            .iter()
            .enumerate()
            .map(|(i, l)| action(Glyph::Globe, l.to_uppercase(), "", Act::Stt(SttAct::Language(i))))
            .collect();
        let lang = a.tools.stt.active_lang().to_uppercase();
        if !langs.is_empty() {
            button(a, c, rect(PAGE.x + 293., PAGE.y, 100., 32.), Glyph::Down, &lang, Act::Menu(langs), false);
        }
        let mut packs: Vec<_> =
            a.tools.stt.downloaded.iter().enumerate().map(|(i, m)| action(Glyph::Mic, &m.name, "", Act::Stt(SttAct::Model(i)))).collect();
        packs.push(action(Glyph::Gear, "Manage models", "", Act::Stt(SttAct::OpenModels)));
        let pack = a.tools.stt.active_model().map(|m| m.name.clone()).unwrap_or_default();
        button(a, c, rect(PAGE.x + 401., PAGE.y, 248., 32.), Glyph::Down, &pack, Act::Menu(packs), false);
        let primary = rect(PAGE.right() - 160., PAGE.y, 160., 32.);
        if a.tools.stt.active_source().is_some() {
            button(a, c, primary, Glyph::Mic, "Record", Act::Stt(SttAct::ToggleRecord), true);
        } else {
            button(a, c, primary, Glyph::Restart, "Refresh inputs", Act::Stt(SttAct::RefreshSources), false);
        }
    }
    if a.tools.stt.doc.active().is_empty() {
        let label = if !ready {
            "Choose a speech model to get started"
        } else if live {
            "Your words will appear here"
        } else if a.tools.stt.active_source().is_none() {
            "Choose an available audio input"
        } else {
            "Press Space to start recording"
        };
        a.kit.middle(c, stage, label, 16., Weight::Medium, TEXT);
        if !ready {
            button(
                a,
                c,
                rect(stage.x + stage.w / 2. - 90., stage.y + stage.h / 2. + 26., 180., 32.),
                Glyph::Download,
                "Choose model",
                Act::Stt(SttAct::OpenModels),
                true,
            );
        }
    } else {
        a.tools.stt.doc.draw(&mut a.kit, c, stage, live);
    }
    let bar = rect(PAGE.x, PAGE.bottom() - 32., PAGE.w, 32.);
    if let Some(e) = &a.tools.stt.error {
        if a.tools.stt.doc.active().is_empty() {
            a.kit.line(c, bar.x + 8., bar.y + 16., bar.w - 16., e, 13., Weight::Medium, TEXT);
            return true;
        }
    }
    if !live && !a.tools.stt.doc.active().is_empty() {
        let mut buttons = Vec::new();
        buttons.push((Glyph::Copy, "Copy", Act::Stt(SttAct::Copy)));
        buttons.push((Glyph::Keyboard, "Copy and close", Act::Stt(SttAct::CopyClose)));
        buttons.push((Glyph::Translate, "Translate", Act::Stt(SttAct::Translate)));
        buttons.push((Glyph::Book, "Define", Act::Stt(SttAct::Define)));
        buttons.push((Glyph::Globe, "Web", Act::Stt(SttAct::WebSearch)));
        buttons.push((Glyph::Star, "Library", Act::Stt(SttAct::SaveLibrary)));
        if crate::models::can_speak(&a.world.set) {
            buttons.push((Glyph::Volume, "Speak", Act::Stt(SttAct::Speak)));
        }
        buttons.push((Glyph::Check, "Select all", Act::Stt(SttAct::SelectAll)));
        buttons.push((Glyph::Trash, "Clear", Act::Stt(SttAct::ClearTranscript)));
        actions(a, c, bar, buttons);
    } else {
        a.kit.line(
            c,
            bar.x + 8.,
            bar.y + 16.,
            bar.w - 16.,
            if a.tools.stt.dictating {
                "Press Space or run zeph dictate again to copy and close."
            } else {
                "Audio stays on this device. Closing Zeph stops recording."
            },
            12.,
            Weight::Regular,
            MUTED,
        );
    }
    true
}
pub fn dragged(a: &mut App, from: (f32, f32), to: (f32, f32)) {
    a.tools.stt.doc.select(from, to);
    a.dirty = true;
}
pub fn wheel(a: &mut App, dy: f32) -> bool {
    a.tools.stt.doc.scroll(dy);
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
            if !a.tools.stt.doc.selection.is_empty() {
                a.tools.stt.doc.selection = 0..0;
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
