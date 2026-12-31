//! The chat page's setup and the talk of the last seven days, kept in the
//! app's own folder on this phone and nowhere else (backups are off).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;

use xlqy_core::chat_window::{encode_choices, restore_choices, Moment};
use xlqy_core::UiModel;

const CHOICES: &str = "chat.ini";
const HISTORY: &str = "chat-history";
/// New lines wait this long, so that a busy channel is not stored line by line.
const SAVE_EVERY_MS: u64 = 5_000;

#[derive(Default)]
pub struct ChatFile {
    dir: Option<PathBuf>,
    choices: Option<String>,
    history_at_ms: u64,
}

impl ChatFile {
    pub fn open(dir: Option<&Path>, model: &mut UiModel, now: Moment) -> Self {
        let read = |name| std::fs::read_to_string(dir?.join(name)).ok();
        if let Some(stored) = read(CHOICES) {
            restore_choices(model, &stored);
        }
        if let Some(stored) = read(HISTORY) {
            model.chat_window.history.restore(&stored, now.unix);
        }
        Self {
            dir: dir.map(Path::to_owned),
            choices: Some(encode_choices(model)),
            history_at_ms: 0,
        }
    }

    /// Store what changed. Clearing the log is stored at once.
    pub fn save(&mut self, model: &mut UiModel, now_ms: u64) {
        let Some(dir) = &self.dir else {
            return;
        };
        let choices = encode_choices(model);
        if self.choices.as_ref() != Some(&choices) {
            write(dir.join(CHOICES), choices.clone());
            self.choices = Some(choices);
        }
        let history = &mut model.chat_window.history;
        let due = now_ms.saturating_sub(self.history_at_ms) >= SAVE_EVERY_MS;
        if history.has_changed() && (due || history.is_empty()) {
            write(dir.join(HISTORY), history.take_changed().unwrap_or_default());
            self.history_at_ms = now_ms;
        }
    }
}

/// The game's thread does not wait for the disk; one writer keeps the order.
fn write(path: PathBuf, text: String) {
    static WRITER: OnceLock<Sender<(PathBuf, String)>> = OnceLock::new();
    let writer = WRITER.get_or_init(|| {
        let (sender, jobs) = channel::<(PathBuf, String)>();
        std::thread::spawn(move || {
            for (path, text) in jobs {
                let done = if text.is_empty() {
                    std::fs::remove_file(&path).or_else(|error| match error.kind() {
                        std::io::ErrorKind::NotFound => Ok(()),
                        _ => Err(error),
                    })
                } else {
                    std::fs::write(&path, text)
                };
                if let Err(error) = done {
                    crate::client_log::record(&format!("chat not saved: {error}"));
                }
            }
        });
        sender
    });
    let _ = writer.send((path, text));
}

#[cfg(test)]
#[path = "chat_file_tests.rs"]
mod tests;
