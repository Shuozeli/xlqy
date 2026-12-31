//! The chat window's setup and the talk of the last seven days, kept on the
//! player's own computer and nowhere else: `localStorage` in a browser, the
//! desktop shell's store in the desktop version. Scripted runs without a shell
//! keep nothing.

use bevy::prelude::*;
use xlqy_core::chat_window::{encode_choices, restore_choices, Moment};
use xlqy_core::UiModel;

/// New lines wait this long, so that a busy channel is not stored line by line.
const SAVE_EVERY_SECONDS: f64 = 5.0;

#[derive(Default)]
pub(crate) struct Saved {
    choices: Option<String>,
    history_at: f64,
}

#[derive(Clone, Copy)]
enum Kept {
    Choices,
    History,
}

/// The player's own clock now.
fn now() -> Moment {
    let clock = crate::screen_ui::hud::local_time();
    Moment {
        unix: unix_seconds(),
        month: clock.month,
        day: clock.day,
        minute_of_day: u16::from(clock.hour) * 60 + u16::from(clock.minute),
    }
}

#[cfg(target_arch = "wasm32")]
fn unix_seconds() -> u64 {
    (js_sys::Date::now() / 1000.0) as u64
}

#[cfg(not(target_arch = "wasm32"))]
fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

pub(crate) fn load_into(model: &mut UiModel) {
    if let Some(stored) = read(Kept::Choices) {
        restore_choices(model, &stored);
    }
    if let Some(stored) = read(Kept::History) {
        model.chat_window.history.restore(&stored, unix_seconds());
    }
}

/// New chat lines get the player's own time, and what the chat popup shows
/// counts as read.
pub(crate) fn observe(mut model: ResMut<crate::ui::UiRes>) {
    let now = now();
    if let Some(world) = super::inbox::FBS_WORLD.lock().unwrap().as_ref() {
        let model = model.bypass_change_detection();
        model.0.chat_window.folded = !model.0.is_open(xlqy_core::WindowId::Chat);
        model.0.chat_window.observe(&world.chat_log, &world.char.name, now);
    }
}

/// Store what changed. Clearing the log is stored at once.
pub(crate) fn save(mut model: ResMut<crate::ui::UiRes>, time: Res<Time<Real>>, mut saved: Local<Saved>) {
    let model = &mut model.bypass_change_detection().0;
    let choices = encode_choices(model);
    if saved.choices.as_ref() != Some(&choices) {
        if saved.choices.is_some() {
            write(Kept::Choices, Some(&choices));
        }
        saved.choices = Some(choices);
    }
    let history = &mut model.chat_window.history;
    let now = time.elapsed_secs_f64();
    if history.has_changed() && (history.is_empty() || now - saved.history_at >= SAVE_EVERY_SECONDS) {
        let text = history.take_changed().unwrap_or_default();
        write(Kept::History, (!text.is_empty()).then_some(&text));
        saved.history_at = now;
    }
}

#[cfg(target_arch = "wasm32")]
fn key(kept: Kept) -> &'static str {
    match kept {
        Kept::Choices => "xlqy.chat",
        Kept::History => "xlqy.chat-history",
    }
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[cfg(target_arch = "wasm32")]
fn read(kept: Kept) -> Option<String> {
    storage()?.get_item(key(kept)).ok().flatten()
}

#[cfg(target_arch = "wasm32")]
fn write(kept: Kept, text: Option<&str>) {
    let Some(storage) = storage() else {
        return;
    };
    let _ = match text {
        Some(text) => storage.set_item(key(kept), text),
        None => storage.remove_item(key(kept)),
    };
}

#[cfg(not(target_arch = "wasm32"))]
fn value(kept: Kept) -> xlqy_desktop_shell::StoredValue {
    match kept {
        Kept::Choices => xlqy_desktop_shell::StoredValue::Chat,
        Kept::History => xlqy_desktop_shell::StoredValue::ChatHistory,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read(kept: Kept) -> Option<String> {
    use crate::net::desktop_shell;
    desktop_shell::is_running().then(|| desktop_shell::load(value(kept))).flatten()
}

#[cfg(not(target_arch = "wasm32"))]
fn write(kept: Kept, text: Option<&str>) {
    use crate::net::desktop_shell;
    if desktop_shell::is_running() {
        desktop_shell::store(value(kept), text);
    }
}
