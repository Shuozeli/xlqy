//! Sound output of the native client: the current music track and short
//! effects, on one thread that owns the output device.
//!
//! The volumes, the three voices per effect and the pause while minimised
//! are the browser build's (`music/player.rs`, `game_render/vfx/sound.rs`).
//! `XLQY_MUTE=1` plays everything at volume zero (automated runs).

mod board;
mod device;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{LazyLock, Mutex};

enum Command {
    Music(String),
    StopMusic,
    /// Minimised: pause the track and cut the effects.
    Hold,
    Resume,
    Effect {
        reference: String,
        gain: f32,
    },
    Preload(String),
}

static COMMANDS: LazyLock<Mutex<Option<Sender<Command>>>> =
    LazyLock::new(|| Mutex::new(device::start()));
static HELD: AtomicBool = AtomicBool::new(false);
/// The current track played to its end.
static ENDED: AtomicBool = AtomicBool::new(false);

fn send(command: Command) {
    if let Some(commands) = COMMANDS.lock().unwrap().as_ref() {
        let _ = commands.send(command);
    }
}

pub(crate) fn play_music(reference: &str) {
    ENDED.store(false, Ordering::Release);
    send(Command::Music(reference.to_owned()));
}

pub(crate) fn stop_music() {
    ENDED.store(false, Ordering::Release);
    send(Command::StopMusic);
}

pub(crate) fn music_ended() -> bool {
    ENDED.load(Ordering::Acquire)
}

/// Silence while the window is minimised; called on every hidden update.
pub(crate) fn hold() {
    if !HELD.swap(true, Ordering::AcqRel) {
        send(Command::Hold);
    }
}

pub(crate) fn resume() {
    if HELD.swap(false, Ordering::AcqRel) {
        send(Command::Resume);
    }
}

pub(crate) fn play_effect(reference: &str, gain: f32) {
    send(Command::Effect {
        reference: reference.to_owned(),
        gain,
    });
}

pub(crate) fn preload_effect(reference: &str) {
    send(Command::Preload(reference.to_owned()));
}
