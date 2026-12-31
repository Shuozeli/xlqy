//! 教程 on the phone: the system's browser opens the page and the game waits
//! behind it (`set_app_paused` keeps the session). `guide` is another thing:
//! 自动寻路 and 自动任务.

use std::sync::Mutex;

use godot::classes::Os;
use godot::global::Error;
use godot::obj::Singleton;
use xlqy_core::guide_links::{self, GuideTopic, Opening};

/// The topic a tap asked for, and whether the website is in reach.
static LOOKED_UP: Mutex<Option<(GuideTopic, bool)>> = Mutex::new(None);

/// Android opens an address without asking whether there is a network. The
/// lookup answers that; it may take seconds, so it has a thread of its own.
pub(crate) fn open(topic: GuideTopic) {
    std::thread::spawn(move || {
        let found = guide_links::website_in_reach();
        *LOOKED_UP.lock().unwrap() = Some((topic, found));
    });
}

/// Every frame, on Godot's thread.
pub(crate) fn poll() {
    let Some((topic, found)) = LOOKED_UP.lock().unwrap().take() else {
        return;
    };
    let opening = if found { shell_open(&guide_links::url(topic)) } else { Opening::Offline };
    if let Some(text) = guide_links::notice(opening) {
        if let Some(world) = crate::FBS_WORLD.lock().unwrap().as_mut() {
            xlqy_core::action_feedback::push_system_line(world, text.to_owned());
            crate::FBS_WORLD_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

fn shell_open(url: &str) -> Opening {
    crate::client_log::record(&format!("[guide] {url}"));
    if Os::singleton().shell_open(url) == Error::OK {
        Opening::Opened
    } else {
        Opening::Failed
    }
}
