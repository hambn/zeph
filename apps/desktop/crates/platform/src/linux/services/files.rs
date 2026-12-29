//! The file manager.

use crate::linux::bus::{Bus, V, s};

/// Show files in the file manager, selected.
pub fn reveal(paths: &[String], token: &str) -> bool {
    let Ok(mut b) = Bus::session() else { return false };
    let list = V::Arr("s".into(), paths.iter().map(|p| s(&format!("file://{}", engine::web::encode_path(p)))).collect());
    b.call_with("org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1", "ShowItems", &[list, s(token)], &[], 10_000).is_ok()
}
