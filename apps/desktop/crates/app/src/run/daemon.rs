//! The launcher: it waits in the background with everything ready, and shows
//! itself when it is told to.

use super::{fail, fonts};
use crate::desk;
use crate::here::door::{self, Door};
use crate::here::{self, Client};
use crate::item::{Mode, named};
use crate::launcher::{App, view};
use crate::load::{self, Meter};
use crate::prefs;
use engine::folders;
use engine::settings::Settings;
use host::{Event, Frame, Host, Shape};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long a launcher that is not to stay goes on after it is closed.
const LINGER: Duration = Duration::from_secs(2);
/// How long after it is closed before idle cgroup memory limits lock in.
const SETTLES: Duration = Duration::from_secs(1);

struct Launcher {
    // First, so that they are the first to go: who waits for the end of this
    // looks for them.
    door: Door,
    figures: Option<Door>,
    host: Client,
    app: App,
    /// How large everything is; it stays the same while the window is open.
    size: f32,
    times: Times,
}

pub fn run(first: Option<&str>) {
    sys::tune_memory();
    let mut host = here::connect(false);
    let door = Door::open(door::LAUNCHER, &mut host).unwrap_or_else(|e| fail(e));
    let figures = Door::open(door::FIGURES, &mut host).ok();
    here::hold_keys(&door);
    // This is the only launcher now, so the folders can go where they belong.
    folders::settle();
    let set = Settings::load();
    if let Err(e) = folders::follow(&set) {
        eprintln!("zeph: a folder could not be moved: {e}");
    }
    crate::rivals::wanted::follow(&set);
    let fonts = fonts();
    let waker = host.waker();
    let mut app = App::new(fonts, Arc::new(move || waker.wake()));
    app.world.unload_apps();
    app.kit.fonts.release();
    app.kit.work.retire();
    sys::trim_memory();
    if first.is_none() {
        desk::system().limit_memory(prefs::memory_bytes(&app.world.set, "memory.idle"));
    }

    let mut l =
        Launcher { door, figures, host, app, size: 1.0, times: Times { on: std::env::var_os("ZEPH_TIMES").is_some(), asked: None, painted: None, last: None } };
    let mut commands: Vec<(String, String)> = first.map(|c| (c.to_string(), door::token())).into_iter().collect();
    let mut events = Vec::new();
    let mut meter = Meter::new();
    // Since when it has been closed, when it is not to stay.
    let mut closed: Option<Instant> = None;
    // When to give back the memory it took.
    let mut trim: Option<Instant> = None;
    loop {
        for (c, token) in commands.drain(..) {
            if c == "quit" {
                return l.app.keep_left();
            }
            l.obey(&c, &token);
        }
        if std::mem::take(&mut l.app.want_hide) && l.host.visible() {
            l.host.hide();
            l.app.close();
            trim = Some(Instant::now() + SETTLES);
        }
        if std::mem::take(&mut l.app.gives_back) && !l.host.visible() {
            trim = trim.or(Some(Instant::now()));
        }
        // Once settled after closing, finish retiring threads/models, trim
        // heap pages and request any optional idle limit.
        if trim.is_some_and(|t| t <= Instant::now()) {
            trim = None;
            if !l.host.visible() && super::recording::busy() {
                // A stopped stream may still be returning model pages to the OS.
                trim = Some(Instant::now() + Duration::from_millis(200));
            } else if !l.host.visible() {
                l.app.kit.work.retire();
                crate::models::hub().clear();
                sys::trim_memory();
                desk::system().limit_memory(prefs::memory_bytes(&l.app.world.set, "memory.idle"));
            } else {
                sys::trim_memory();
            }
        }
        if l.host.visible() && l.app.dirty && l.host.ready() {
            l.draw();
        }
        // Nobody is to notice that a newer version takes its place.
        let unseen = !l.host.visible() && !l.host.holds_copy() && l.app.want_show.is_none();
        let update = l.app.keep_new(unseen);
        let models = l.app.keep_models();
        let ready = l.app.keep_ready(unseen);
        // Something copied from here lives only as long as this program does.
        let leaving = !l.host.visible() && !l.app.world.stays() && !l.host.holds_copy();
        closed = leaving.then(|| closed.unwrap_or_else(Instant::now));
        // A moment for what the last key press set going.
        if closed.is_some_and(|t| t.elapsed() >= LINGER) && !l.app.kit.work.busy() && l.app.want_show.is_none() {
            commands = l.door.heard();
            if commands.is_empty() {
                return l.app.keep_left();
            }
            closed = None;
            continue;
        }
        let wait = if !l.host.visible() {
            closed.map(|t| LINGER.saturating_sub(t.elapsed()).as_millis().max(100) as u32)
        } else if l.app.dirty && l.host.ready() {
            Some(0)
        } else {
            Some(l.app.idle())
        };
        let trims = trim.map(|t| t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1);
        let wait = wait.into_iter().chain(update).chain(models).chain(ready).chain(trims).min();
        l.host.no_pictures = !l.app.tools.clipboard.pictures || !l.app.world.has(Mode::Clipboard);
        l.host.events(wait, &mut events);
        if l.host.lost {
            here::restart(&l.door);
        }
        commands.extend(l.door.heard());
        events.drain(..).for_each(|e| l.handle(e));
        l.app.finish();
        l.come_back();
        l.app.tick();
        if std::mem::take(&mut l.app.tools.stt.copy_ready) {
            let dictated = std::mem::take(&mut l.app.tools.stt.dictating);
            let text = l.app.tools.stt.finished_text();
            if !text.is_empty() {
                l.host.copy(&host::Clip::Text(text));
                if dictated {
                    l.app.want_hide = true;
                } else {
                    l.app.tell("Transcript copied");
                }
            }
        }
        meter.turn(l.host.visible().then_some(l.app.mode));
        if let Some(d) = &l.figures {
            d.answer(|| load::report(&l.app));
        }
        sys::collect_children();
    }
}

impl Launcher {
    /// Do what another process, or a shortcut, asks for.
    fn obey(&mut self, command: &str, token: &str) {
        let (verb, rest) = command.split_once(' ').unwrap_or((command, ""));
        let (mode, text) = rest.split_once(' ').unwrap_or((rest, ""));
        match verb {
            "stop-jobs" => {
                super::worker::stop_index();
                super::worker::stop_ocr();
                if self.app.tools.ocr.busy {
                    self.app.tools.ocr.clear();
                    self.app.dirty = true;
                }
                if self.app.tools.stt.session.is_some() {
                    crate::tools::stt::acts::stop(&mut self.app, &mut self.host);
                }
            }
            "dictate" => {
                self.app.freshen();
                if !self.app.world.has(Mode::Stt) {
                    if !self.host.visible() {
                        self.show(Mode::Home, token);
                    }
                    self.app.tell("Enable Speech to text in Settings first");
                    return;
                }
                if self.app.tools.stt.session.is_some() {
                    crate::tools::stt::acts::stop(&mut self.app, &mut self.host);
                    return;
                }
                if !self.host.visible() {
                    self.show(Mode::Stt, token);
                }
                if self.app.mode != Mode::Stt {
                    self.app.enter(Mode::Stt);
                }
                crate::tools::stt::acts::dictate(&mut self.app);
            }
            "hide" if self.host.visible() => self.app.put_aside(),
            "hide" => {}
            "reload" => {
                self.app.reload();
                let key = if self.host.visible() || super::recording::busy() { "memory.active" } else { "memory.idle" };
                desk::system().limit_memory(prefs::memory_bytes(&self.app.world.set, key));
            }
            "keys" => here::hold_keys(&self.door),
            "forget" => self.app.forget(mode),
            // One that nobody can type into is not what they want to be rid of.
            "toggle" if self.host.visible() => {
                if !self.host.regain() {
                    self.app.put_aside();
                }
            }
            _ => {
                let mode = if mode == "graph" { Mode::Graph } else { named(mode).unwrap_or(Mode::Home) };
                if self.host.visible() {
                    self.app.enter(mode);
                } else {
                    self.times.asked = Some(Instant::now());
                    self.show(mode, token);
                }
                if !text.is_empty() {
                    self.app.type_in(text);
                }
            }
        }
    }

    /// Open it where and as large as it was chosen.
    fn show(&mut self, mode: Mode, token: &str) {
        let (host, app) = (&mut self.host, &mut self.app);
        app.freshen();
        // Lift the idle cgroup memory cap before allocating the Wayland surface
        // and UI caches so opening the launcher is never constrained by idle limits.
        desk::system().limit_memory(prefs::memory_bytes(&app.world.set, "memory.active"));
        app.set_blurs(host.blurs());
        self.size = app.skin.size;
        host.no_blur = !app.skin.blur;
        let of = |n: u32| (n as f32 * self.size).round() as u32;
        host.show(of(view::SURFACE.0), of(view::SURFACE.1), larger(view::FULL, self.size), app.skin.place, Some(token).filter(|t| !t.is_empty()));
        app.open(mode, host);
    }

    /// Something that went on while it was closed is done and wants to be seen.
    fn come_back(&mut self) {
        let Some((mode, text, say)) = self.app.want_show.take() else { return };
        if !self.host.visible() {
            self.show(mode, "");
        }
        self.app.show_text(mode, &text);
        if let Some(s) = say {
            self.app.tell(s);
        }
    }

    fn draw(&mut self) {
        let (app, size) = (&mut self.app, self.size);
        app.dirty = app.step();
        let start = Instant::now();
        let glass: Vec<Shape> = view::glass(app).into_iter().map(|g| larger(g, size)).collect();
        self.host.draw(&glass, &mut |f| view::draw(app, Frame { scale: f.scale * size, ..f }));
        app.dirty |= app.kit.pics.more;
        self.times.drawn(start);
    }

    fn handle(&mut self, e: Event) {
        match e {
            Event::Ready => self.app.dirty = true,
            Event::Frame => self.times.seen(),
            Event::Move(x, y) => self.app.handle(Event::Move(x / self.size, y / self.size), &mut self.host),
            e => self.app.handle(e, &mut self.host),
        }
    }
}

fn larger(s: Shape, k: f32) -> Shape {
    Shape { x: s.x * k, y: s.y * k, w: s.w * k, h: s.h * k, radius: s.radius * k }
}

/// How long it takes to be there, said when `ZEPH_TIMES` is set.
struct Times {
    on: bool,
    asked: Option<Instant>,
    painted: Option<Instant>,
    /// When the last frame was begun.
    last: Option<Instant>,
}

impl Times {
    fn drawn(&mut self, start: Instant) {
        if self.on {
            let after = self.last.replace(start).map_or(0.0, |t| (start - t).as_secs_f32());
            eprintln!("frame {:.2} ms, {:.1} after the last", start.elapsed().as_secs_f32() * 1000.0, after * 1000.0);
            if let Some(t) = self.asked.take() {
                eprintln!("first picture handed over after {:.2} ms", t.elapsed().as_secs_f32() * 1000.0);
                self.painted = Some(t);
            }
        }
    }

    fn seen(&mut self) {
        if let Some(t) = self.painted.take() {
            eprintln!("on screen after {:.2} ms", t.elapsed().as_secs_f32() * 1000.0);
        }
    }
}
