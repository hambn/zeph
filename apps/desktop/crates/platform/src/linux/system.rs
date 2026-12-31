//! Linux as a whole, as Zeph asks for it.

use crate::linux::desktops;
use crate::linux::services::{emoji, files, media, power, processes, screen, sound};
use host::system::Known;
use host::system::Panel;
use host::system::Site;
use host::keys::Shortcuts;
use host::system::{AudioSource, Capture, Figures, Outcome, Player, Processes, Stream, System};
use std::path::Path;
use std::time::SystemTime;

pub struct Linux;

impl System for Linux {
    fn players(&self) -> Vec<Player> {
        media::players()
    }

    fn media(&self, player: &str, what: &str) -> Outcome {
        media::media(player, what)
    }

    fn streams(&self) -> (Vec<Stream>, Vec<Stream>) {
        sound::ask()
    }

    fn sound(&self, stream: u32, now: f64, what: &str) -> Outcome {
        sound::turn(stream, now, what)
    }

    fn play(&self, file: &Path) -> Outcome {
        sound::play(file)
    }

    fn speaks(&self) -> bool {
        sound::speaks()
    }

    fn speak(&self, language: &str, text: &str) -> Outcome {
        sound::speak(language, text)
    }

    fn able(&self) -> Vec<&'static str> {
        power::able()
    }

    fn power(&self, what: &str) -> Outcome {
        power::power(what)
    }

    fn brightness(&self, percent: u32) -> Outcome {
        screen::brightness(percent)
    }

    fn processes(&self) -> Processes {
        processes::processes()
    }

    fn figures(&self, pid: i32) -> Option<Figures> {
        processes::figures(pid)
    }

    fn own_scope(&self, pid: u32, name: &str) {
        processes::own_scope(pid, name);
    }

    fn limit_memory(&self, bytes: Option<u64>) {
        processes::limit_memory(bytes);
    }

    fn preview(&self, window: &str) -> Option<(usize, usize, Vec<u32>)> {
        desktops::kde::preview(window)
    }

    fn reveal(&self, paths: &[String], token: &str) -> bool {
        files::reveal(paths, token)
    }

    fn pick_color(&self) -> Outcome<Option<u32>> {
        screen::pick_color()
    }

    fn capture_screen(&self) -> Outcome<Option<Capture>> {
        screen::capture_screen()
    }

    fn audio_sources(&self) -> Vec<AudioSource> {
        sound::audio_sources()
    }

    fn type_text(&self, text: &str) -> Outcome {
        sound::type_text(text)
    }

    fn emoji(&self) -> Vec<Known> {
        emoji::known()
    }

    fn sites(&self) -> Vec<Site> {
        desktops::kde::sites()
    }

    fn accent(&self) -> Option<u32> {
        desktops::kde::accent()
    }

    fn window_colors(&self) -> Option<(u32, u32)> {
        desktops::kde::window_colors()
    }

    fn animations(&self) -> bool {
        desktops::kde::animations()
    }

    fn shortcut_page(&self) -> Option<&'static [&'static str]> {
        desktops::shortcut_page()
    }

    fn shortcuts(&self) -> Option<Box<dyn Shortcuts>> {
        desktops::shortcuts()
    }

    fn has_panels(&self) -> bool {
        desktops::has_panels()
    }

    fn panels_stamp(&self) -> Option<SystemTime> {
        desktops::panels_stamp()
    }

    fn panels(&self) -> Vec<Panel> {
        desktops::panels()
    }
}
