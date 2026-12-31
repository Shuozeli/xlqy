//! The few small files under `files/error-reports`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use super::event::random_id;

/// Reports kept for the next start when there was no connection.
const WAITING: usize = 5;

/// Left while the game is on the screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Mark {
    /// Unix seconds of the start.
    pub started: u64,
    pub release: String,
    pub logic: u64,
}

#[derive(Clone)]
pub(super) struct Disk {
    dir: PathBuf,
    /// The game is on the screen: there may be a mark.
    front: Arc<AtomicBool>,
    mark: Arc<Mutex<()>>,
}

impl Disk {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, front: Arc::default(), mark: Arc::default() }
    }

    fn write(&self, name: &str, text: &str) -> bool {
        fs::create_dir_all(&self.dir).is_ok() && fs::write(self.dir.join(name), text).is_ok()
    }

    fn take(&self, name: &str) -> Option<String> {
        let path = self.dir.join(name);
        let text = fs::read_to_string(&path).ok();
        // Gone before it is used: a report that breaks the start is not tried twice.
        match fs::remove_file(&path) {
            Ok(()) => text,
            Err(_) => None,
        }
    }

    pub fn take_mark(&self) -> Option<Mark> {
        serde_json::from_str(&self.take("running")?).ok()
    }

    /// Leave the mark, as long as the game is on the screen.
    pub fn leave_mark(&self, mark: &Mark) {
        let _one_at_a_time = self.mark.lock().unwrap();
        if self.front.load(Ordering::Acquire) {
            self.write("running", &serde_json::to_string(mark).unwrap_or_default());
        }
    }

    fn remove_mark(&self) {
        let _one_at_a_time = self.mark.lock().unwrap();
        let _ = fs::remove_file(self.dir.join("running"));
    }

    pub fn set_front(&self, on: bool) {
        self.front.store(on, Ordering::Release);
        if !on {
            self.remove_mark();
        }
    }

    pub fn write_panic(&self, body: &str) {
        self.write("panic", body);
    }

    pub fn has_panic(&self) -> bool {
        self.dir.join("panic").exists()
    }

    pub fn take_panic(&self) -> Option<String> {
        self.take("panic")
    }

    /// Keep `body` for the next start, if there is room.
    pub fn keep(&self, body: &str) {
        let free = (0..WAITING).find(|index| !self.dir.join(format!("waiting-{index}")).exists());
        if let Some(index) = free {
            self.write(&format!("waiting-{index}"), body);
        }
    }

    pub fn take_waiting(&self) -> Vec<String> {
        (0..WAITING).filter_map(|index| self.take(&format!("waiting-{index}"))).collect()
    }

    /// The player switched the reports off: nothing stays.
    pub fn forget(&self) {
        self.take_waiting();
        self.take_panic();
        self.remove_mark();
    }

    pub fn counts(&self) -> String {
        fs::read_to_string(self.dir.join("counts")).unwrap_or_default()
    }

    pub fn save_counts(&self, text: &str) {
        self.write("counts", text);
    }

    /// The random number of this installation.
    pub fn device(&self) -> String {
        let known = fs::read_to_string(self.dir.join("id")).unwrap_or_default();
        let known = known.trim();
        if known.len() == 32 && known.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return known.to_owned();
        }
        let id = random_id();
        self.write("id", &id);
        id
    }
}
