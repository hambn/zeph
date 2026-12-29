//! The window of the app, in a process of its own that ends with it.

use super::{fonts, launch, talk};
use crate::here::{self, Client, setup};
use crate::here::door::{self, Door};
use crate::control::{ControlApp, Wish, view};
use host::{Clip, Host, Place, Shape};
use std::path::PathBuf;
use std::sync::Arc;

/// Open it at a page, or bring the one that is open to the front.
pub fn open(page: &str) {
    let token = door::token();
    if door::send(door::WINDOW, page, &token) {
        return;
    }
    sys::tune_memory();
    let mut host = here::connect(true);
    host.no_pictures = true;
    host.sizing = Some(view::sizing());
    let door = Door::open(door::WINDOW, &mut host).ok();
    let fonts = fonts();
    let waker = host.waker();
    let mut app = ControlApp::new(fonts, Arc::new(move || waker.wake()));
    app.set_blurs(host.blurs());
    host.no_blur = !app.skin.blur;
    app.go_named(page);
    // Opened here, not come from another page.
    app.behind.clear();
    // Maximized only once it has been seen at its own size, so that the desktop
    // knows where to put it back.
    let mut fill = show(&mut host, &mut app, &token);
    let mut title = String::new();
    let mut events = Vec::new();
    while !app.want_close && !host.lost {
        if app.dirty && host.ready() {
            app.dirty = app.step();
            host.no_blur = !app.skin.blur;
            here::describe(&mut host, !app.skin.look.light, view::larger(&app));
            host.draw(&view::glass(&app), &mut |f| view::draw(&mut app, f));
            app.dirty |= app.kit.pics.more;
            if std::mem::take(&mut fill) {
                host.maximize(true);
            }
        }
        let wait = if app.dirty && host.ready() { Some(0) } else { app.idle() };
        host.events(wait, &mut events);
        events.drain(..).for_each(|e| app.handle(e));
        for (page, token) in door.iter().flat_map(Door::heard) {
            app.want_close |= page == "quit";
            // Without a page, the one that is open stays.
            if !page.is_empty() {
                app.end_search();
                app.go_named(&page);
            }
            host.raise(&token);
        }
        app.finish();
        let name = view::title(&app);
        if name != title {
            host.set_title(&name);
            title = name;
        }
        grant(&mut host, &mut app);
        sys::collect_children();
    }
    app.close();
    keep_size((app.floating.0, app.floating.1, app.maximized));
    drop(door);
    // Last, so that nothing here writes again what was just taken away.
    if app.want_erase {
        drop(host);
        talk::quit();
        if setup::remove() {
            setup::erase();
        }
    }
}

/// As large as it was left, as far as there is room for that now. Says
/// whether it filled the screen.
fn show(host: &mut Client, app: &mut ControlApp, token: &str) -> bool {
    let (w, h, filled) = kept_size().unwrap_or((view::PANEL.w as u32, view::PANEL.h as u32, false));
    let least = view::sizing().min;
    let most = host.screen().unwrap_or((u32::MAX, u32::MAX));
    let (w, h) = (w.min(most.0).max(least.0), h.min(most.1).max(least.1));
    app.resized(w, h, here::FRAMED, false);
    let [left, top, right, bottom] = view::sizing().margin;
    let glass = Shape { w: w as f32, h: h as f32, ..view::FULL };
    host.show(w + left + right, h + top + bottom, glass, Place::default(), Some(token).filter(|t| !t.is_empty()));
    filled
}

/// Do what the app asks of its window and of the desktop.
fn grant(host: &mut Client, app: &mut ControlApp) {
    host.cursor(app.cursor);
    host.all_keys(app.record.is_some());
    match app.want_window.take() {
        Some(Wish::Carry) => host.carry(),
        Some(Wish::Minimize) => host.minimize(),
        Some(Wish::Maximize(on)) => host.maximize(on),
        Some(Wish::Stretch(edges)) => host.stretch(edges),
        Some(Wish::Menu(x, y)) => host.window_menu(x, y),
        None => {}
    }
    if let Some(t) = app.want_copy.take() {
        host.copy(&Clip::Text(t));
    }
    if std::mem::take(&mut app.want_launcher) {
        // With the right to take the keyboard from this window.
        launch("show", &host.focus_token().unwrap_or_default());
    }
}

fn size_file() -> PathBuf {
    engine::dirs::state().join("window")
}

/// The size the window was left at, and whether it filled the screen.
fn kept_size() -> Option<(u32, u32, bool)> {
    let text = std::fs::read_to_string(size_file()).ok()?;
    let mut words = text.split_whitespace();
    Some((words.next()?.parse().ok()?, words.next()?.parse().ok()?, words.next() == Some("maximized")))
}

fn keep_size(now: (u32, u32, bool)) {
    if kept_size() != Some(now) {
        let _ = std::fs::write(size_file(), format!("{} {}{}\n", now.0, now.1, if now.2 { " maximized" } else { "" }));
    }
}
