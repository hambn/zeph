//! The extensions that run, and what they answered.

use crate::item::Mode;
use crate::launcher::App;
use crate::prefs;
use crate::work::{Done, Lane};
use engine::extend::{self, Extension};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[derive(Default)]
pub struct State {
    /// The extensions that are turned on, and what the last one listed for
    /// which text.
    pub on: Vec<Extension>,
    pub listed: Option<(String, String, Result<Vec<extend::Line>, String>)>,
    turn: Arc<AtomicU64>,
}

/// The settings were read.
pub fn settle(a: &mut App) {
    let ours = |e: &Extension| prefs::on(&a.set, &prefs::extension(&e.id));
    // The folder is only looked at when one of them is turned on.
    a.features.extensions.on = if a.set.any("ext.") { extend::all().0.into_iter().filter(ours).collect() } else { Vec::new() };
}

impl App {
    /// “weather oslo”, if an extension has the keyword “weather”.
    pub fn extension<'a>(&self, text: &'a str) -> Option<(&Extension, &'a str)> {
        let (word, rest) = text.trim_start().split_once(' ')?;
        let word = word.to_lowercase();
        self.features.extensions.on.iter().find(|e| e.keyword == word).map(|e| (e, rest.trim()))
    }

    /// Have the extension that is spoken to list something, and stop any other.
    pub fn ask_extension(&mut self) {
        let mine = self.features.extensions.turn.fetch_add(1, Ordering::Relaxed) + 1;
        if self.mode != Mode::Home || self.features.extensions.on.is_empty() {
            return;
        }
        let Some((e, q)) = self.extension(&self.field.text) else { return };
        if (q.is_empty() && !e.eager) || self.features.extensions.listed.as_ref().is_some_and(|l| l.0 == e.id && l.1 == q && l.2.is_ok()) {
            return;
        }
        let (e, q, turn) = (e.clone(), q.to_string(), self.features.extensions.turn.clone());
        let (tx, wake) = self.kit.work.sender();
        let _ = std::thread::Builder::new().name("extension".into()).stack_size(1 << 20).spawn(move || {
            let old = || turn.load(Ordering::Relaxed) != mine;
            std::thread::sleep(Duration::from_millis(140));
            if old() {
                return;
            }
            let r = e.ask(&q, &old);
            if !old() {
                let _ = tx.send(Box::new(move |a: &mut App| {
                    a.features.extensions.listed = Some((e.id, q, r));
                    a.rebuild(true);
                }) as Done);
                wake();
            }
        });
    }

    pub fn extend(&mut self, id: &str, what: String) {
        let Some(e) = self.features.extensions.on.iter().find(|e| e.id == id).cloned() else { return };
        self.kit.work.run(Lane::Slow, move || {
            let r = e.act(&what);
            Some(Box::new(move |a: &mut App| {
                a.tell(match r {
                    Ok(t) if t.is_empty() => format!("{} is done", e.name),
                    Ok(t) | Err(t) => t,
                });
                // What it lists may be different now.
                a.features.extensions.listed = None;
                a.ask_extension();
            }) as Done)
        });
    }
}
