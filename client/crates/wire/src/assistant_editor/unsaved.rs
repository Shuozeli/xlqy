//! 应用设置 on a bad link: settings the server had not confirmed when the
//! connection dropped go out once more after the reconnect. The player
//! pressed the button; whether the server got them cannot be known.

use xlqy_app::{SessionScreen, SessionState};

use super::AssistantConfigEditor;
use crate::AssistantConfigState;

/// Remembers the settings being saved until the server answered.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UnsavedSettings {
    held: Option<Held>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Held {
    character: Option<String>,
    settings: AssistantConfigState,
    /// The save they went out with.
    request: Option<u64>,
    /// The connection dropped before the answer.
    dropped: bool,
}

impl UnsavedSettings {
    /// Nothing to save again.
    pub const fn new() -> Self {
        Self { held: None }
    }

    /// Settings of a dropped connection wait to be saved again.
    pub fn waiting(&self) -> bool {
        self.held.as_ref().is_some_and(|held| held.dropped)
    }

    /// Follow the session and its editor; call every frame. `Some` is the
    /// request id of a save that begins now and has to be sent. A draft the
    /// player had not applied is not touched by this.
    pub fn follow(
        &mut self,
        state: &SessionState,
        editor: &mut AssistantConfigEditor,
        next_request: impl FnOnce() -> u64,
    ) -> Option<u64> {
        let live = state.screen == SessionScreen::Game
            && !state.reconnecting()
            && state.pending_logout.is_none();
        if let Some(held) = self.held.as_mut().filter(|held| held.dropped || !live) {
            let same = state.active_character == held.character;
            if !same || !(live || state.reconnecting()) {
                self.held = None;
                return None;
            }
            held.dropped = true;
        }
        if !live {
            return None;
        }
        if self.waiting() {
            if !editor.initialized || editor.syncing {
                return None;
            }
            let mut held = self.held.take()?;
            // They had arrived; only the answer was lost.
            if editor.saved == held.settings {
                return None;
            }
            editor.session_life_display = Some(held.settings.show_life);
            editor.draft = held.settings.clone();
            editor.dirty = true;
            let request = next_request();
            editor.begin_save(request).ok()?;
            held.request = Some(request);
            held.dropped = false;
            self.held = Some(held);
            return Some(request);
        }
        if !editor.saving {
            self.held = None;
        } else if self.held.as_ref().is_none_or(|held| held.request != editor.pending_request_id) {
            self.held = Some(Held {
                character: state.active_character.clone(),
                settings: editor.draft.clone(),
                request: editor.pending_request_id,
                dropped: false,
            });
        }
        None
    }
}

#[cfg(test)]
#[path = "unsaved_tests.rs"]
mod tests;
