//! What the web answered.

use crate::{desk, prefs};
use crate::features::web::list::asked;
use crate::item::Mode;
use crate::launcher::App;
use crate::launcher::filters::{self, Filter};
use crate::work::{Done, Lane};
use engine::pages::{self, Found, Page};
use host::system::Site;
use std::cell::OnceCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[derive(Default)]
pub struct State {
    /// What a search on the web found, and for which text and filters.
    pub results: Option<(String, Vec<Filter>, Vec<Found>)>,
    /// Pages read, or why they could not be.
    pub pages: Vec<(String, Result<Page, String>)>,
    page_turn: Arc<AtomicU64>,
    /// What the desktop can search as well, once a word asked for one of them.
    sites: OnceCell<Vec<Site>>,
}

impl State {
    /// "imdb:matrix": the site and the words. Only with the colon, as many of
    /// the short words are words people type.
    pub fn site<'a>(&self, text: &'a str) -> Option<(&Site, &'a str)> {
        let (key, words) = text.trim_start().split_once(':')?;
        if key.is_empty() || !key.chars().all(char::is_alphanumeric) || words.starts_with("//") {
            return None;
        }
        let key = key.to_lowercase();
        let sites = self.sites.get_or_init(|| desk::system().sites());
        Some((sites.iter().find(|s| s.keys.contains(&key))?, words.trim()))
    }
}

impl App {
    /// Search here rather than in the browser. Only for a key or a click that asked for it.
    pub fn search_web(&mut self, text: String) {
        self.show_text(Mode::Web, &text);
        let service = prefs::get(&self.set, "web.results").to_string();
        if service == "Off" {
            return self.tell("Results here are turned off in the settings");
        }
        let server = prefs::get(&self.set, "web.server").to_string();
        self.waits = Some(format!("Asking {service}…"));
        let filters = self.filters.clone();
        let (special, q) = asked(&text);
        let site = filters.iter().find_map(|f| if let Filter::Site(s) = f { Some(s.clone()) } else { None }).or(special.map(|e| pages::site(e.url).split(':').next().unwrap_or("").to_string()));
        let (q, since) = (q.to_string(), filters::days(self));
        self.kit.work.run(Lane::Slow, move || {
            let r = pages::search(&service, &server, &q, site.as_deref(), since);
            Some(Box::new(move |a: &mut App| {
                let r = r.map(|v| a.features.web.results = Some((text, filters, v)));
                let ok = r.is_ok();
                a.arrived(r);
                if ok && a.mode == Mode::Web {
                    a.sel = 0;
                    a.rebuild(false);
                }
            }) as Done)
        });
    }

    /// Read a page once it was looked at for a moment.
    pub fn read_page(&mut self, url: &str) {
        let mine = self.features.web.page_turn.fetch_add(1, Ordering::Relaxed) + 1;
        if self.features.web.pages.iter().any(|p| p.0 == url) || !prefs::on(&self.set, "web.preview") {
            return;
        }
        let (turn, url) = (self.features.web.page_turn.clone(), url.to_string());
        let (tx, wake) = self.kit.work.sender();
        // Not on the usual threads: a slow site must not hold up the next one.
        let _ = std::thread::Builder::new().name("page".into()).stack_size(1 << 20).spawn(move || {
            std::thread::sleep(Duration::from_millis(220));
            if turn.load(Ordering::Relaxed) != mine {
                return;
            }
            let p = pages::page(&url);
            let _ = tx.send(Box::new(move |a: &mut App| {
                a.features.web.pages.insert(0, (url, p));
                a.features.web.pages.truncate(12);
                a.describe();
                a.dirty = true;
            }) as Done);
            wake();
        });
    }

    /// No page is waited for any longer.
    pub fn leave_page(&mut self) {
        self.features.web.page_turn.fetch_add(1, Ordering::Relaxed);
    }
}
