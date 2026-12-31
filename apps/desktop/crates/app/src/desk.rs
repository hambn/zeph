//! The one door to the system underneath. Nothing else in the tools names
//! an operating system or a desktop.

use host::system::{Figures, Outcome, Player, Processes, System};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// When drawing to files, nothing on the real desktop may be touched.
static PRETEND: AtomicBool = AtomicBool::new(false);
pub fn pretend() {
    PRETEND.store(true, Ordering::Relaxed);
}

/// This program, also when an update took its place while it ran.
pub fn program() -> String {
    let me = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    match me.strip_suffix(" (deleted)") {
        Some(p) => p.to_string(),
        None if me.is_empty() => "zeph".into(),
        None => me,
    }
}

pub fn pretending() -> bool {
    PRETEND.load(Ordering::Relaxed)
}

/// What can be asked of the system, or of a stand-in while pretending.
pub fn system() -> &'static dyn System {
    if pretending() { &Pretend } else { real() }
}

#[cfg(target_os = "linux")]
fn real() -> &'static dyn System {
    &platform::linux::Linux
}

#[cfg(windows)]
fn real() -> &'static dyn System {
    &platform::windows::Windows
}

/// Players and answers for pictures. It only reads from the real one, apart
/// from the scope of a program that really was started.
struct Pretend;
impl System for Pretend {
    fn players(&self) -> Vec<Player> {
        let p = |id: &str, name: &str, entry: &str, title: &str, artist: &str, album: &str, playing| Player { id: id.into(), name: name.into(), entry: entry.into(), title: title.into(), artist: artist.into(), album: album.into(), playing, length: 247.0, at: 92.0, volume: Some(0.7), can: (true, true, true), ..Player::default() };
        vec![p("a", "Elisa", "org.kde.elisa", "Weightless", "Marconi Union", "Ambient Transmissions", true), p("b", "Firefox", "firefox", "A talk about small programs", "", "", false),
            Player { url: "file:///home/you/walk.mkv".into(), can: (false, false, true), ..p("c", "Haruna", "org.kde.haruna", "A walk in the woods", "", "", false) },
            p("d", "Kasts", "org.kde.kasts", "Episode 12: The sea", "Slow Radio", "", false),
            Player { stream_only: true, mic: true, stream: Some(4), length: 0.0, ..p("e", "Discord", "discord", "", "", "", true) },
            Player { stream_only: true, stream: Some(5), length: 0.0, ..p("f", "SuperTuxKart", "supertuxkart", "", "", "", true) }]
    }

    fn media(&self, _: &str, _: &str) -> Outcome {
        Ok(())
    }

    fn sound(&self, _: u32, _: f64, _: &str) -> Outcome {
        Ok(())
    }

    fn play(&self, _: &Path) -> Outcome {
        Ok(())
    }

    fn speaks(&self) -> bool {
        true
    }

    fn speak(&self, _: &str, _: &str) -> Outcome {
        Ok(())
    }

    fn able(&self) -> Vec<&'static str> {
        vec!["Suspend", "Hibernate", "Firmware"]
    }

    fn power(&self, _: &str) -> Outcome {
        Ok(())
    }

    fn brightness(&self, _: u32) -> Outcome {
        Ok(())
    }

    fn processes(&self) -> Processes {
        real().processes()
    }

    fn figures(&self, pid: i32) -> Option<Figures> {
        real().figures(pid)
    }

    fn own_scope(&self, pid: u32, name: &str) {
        real().own_scope(pid, name);
    }

    fn limit_memory(&self, bytes: Option<u64>) {
        if !pretending() {
            real().limit_memory(bytes);
        }
    }

    fn reveal(&self, _: &[String], _: &str) -> bool {
        true
    }

    fn pick_color(&self) -> Outcome<Option<u32>> {
        Ok(Some(0x2dd4bf))
    }

    fn emoji(&self) -> Vec<host::system::Known> {
        real().emoji()
    }

    fn sites(&self) -> Vec<host::system::Site> {
        real().sites()
    }

    fn accent(&self) -> Option<u32> {
        real().accent()
    }

    fn window_colors(&self) -> Option<(u32, u32)> {
        real().window_colors()
    }

    fn animations(&self) -> bool {
        real().animations()
    }

    fn has_panels(&self) -> bool {
        real().has_panels()
    }

    fn panels_stamp(&self) -> Option<std::time::SystemTime> {
        real().panels_stamp()
    }

    fn panels(&self) -> Vec<host::system::Panel> {
        real().panels()
    }
}
