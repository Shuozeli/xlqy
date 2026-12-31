//! Online or offline, remembered between two starts.

use std::path::Path;

use super::available;

/// The last play mode chosen on the login screen (`files/play-mode.txt`).
pub fn load_play_mode(files_dir: Option<&Path>) -> xlqy_app::PlayMode {
    let text = files_dir
        .and_then(|dir| std::fs::read_to_string(dir.join("play-mode.txt")).ok())
        .unwrap_or_default();
    if text.trim() == xlqy_app::PlayMode::Offline.key() && available() {
        xlqy_app::PlayMode::Offline
    } else {
        xlqy_app::PlayMode::Online
    }
}

pub fn save_play_mode(files_dir: Option<&Path>, mode: xlqy_app::PlayMode) {
    if let Some(dir) = files_dir {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(dir.join("play-mode.txt"), mode.key());
    }
}
