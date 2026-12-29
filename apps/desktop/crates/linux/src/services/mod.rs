//! What Linux has whatever the desktop is. Every call here waits for an
//! answer, so none belongs on the thread that draws.

pub mod emoji;
pub mod files;
pub mod media;
pub mod power;
pub mod processes;
pub mod screen;
pub mod sound;

fn said(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::TimedOut => "it did not answer".into(),
        _ => e.to_string(),
    }
}
