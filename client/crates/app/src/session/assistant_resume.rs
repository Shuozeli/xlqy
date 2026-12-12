//! 断线续挂: the 仙侣助手 run a dropped connection interrupted starts again
//! by itself after the automatic reconnect.
//!
//! The server owns the assistant run and keeps it only while the session
//! lives: a dropped connection saves and releases the character, and the
//! next login gets a fresh, stopped runtime (the saved configuration and the
//! character's position are kept). The source client stayed logged in
//! through its relogin, so its 挂机 checkbox simply stayed checked; here the
//! client remembers that the run was on when the connection dropped and,
//! once the reconnect has entered the same character again and the new
//! session's assistant status has arrived, asks the server to start it once.
//!
//! The run resumes only after an unexpected disconnect of a running
//! assistant. A manual stop (nothing is running when the link drops), any
//! logout, a return to the login screen, a kick, a final login refusal and
//! entering a different character all forget it. There is no anchor to walk
//! back to: like 开始挂机, the resumed run fights on the map the character
//! is on after the reconnect.

use super::{SessionScreen, SessionState};

/// The reconnected session's assistant status, as far as resuming needs it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AssistantResumeView {
    /// The new session's assistant snapshot has arrived.
    pub synchronized: bool,
    /// The run checkbox is checked (the assistant runs).
    pub running: bool,
    /// 开始挂机 would be accepted now (idle, configuration loaded).
    pub can_start: bool,
}

/// Remembers a run the connection dropped under until the reconnect resumes it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AssistantResume {
    /// The character last seen with a running assistant in a live game.
    running_in: Option<String>,
    /// The character whose interrupted run waits for the reconnect.
    resume: Option<String>,
}

impl AssistantResume {
    /// Nothing to resume.
    pub const fn new() -> Self {
        Self {
            running_in: None,
            resume: None,
        }
    }

    /// The character waiting for its run to resume, if any.
    pub fn pending_character(&self) -> Option<&str> {
        self.resume.as_deref()
    }

    /// Follow the session and its assistant status; call every frame (and
    /// whenever the session changes). Returns `true` once per interrupted
    /// run, when the platform should send 开始挂机 with the view's revisions.
    pub fn follow(&mut self, state: &SessionState, view: AssistantResumeView) -> bool {
        let live = state.screen == SessionScreen::Game
            && !state.reconnecting()
            && state.pending_logout.is_none();
        if let Some(character) = self.resume.as_deref() {
            if state.screen == SessionScreen::Login
                || state.pending_logout.is_some()
                || state.active_character.as_deref() != Some(character)
            {
                *self = Self::new();
                return false;
            }
            // Still reconnecting, or back in game before the new session's
            // assistant status arrived (the platform clears it at the drop).
            if !live || !view.synchronized {
                return false;
            }
            if view.running {
                // Already running again (started by hand).
                self.resume = None;
                self.running_in = state.active_character.clone();
                return false;
            }
            if !view.can_start {
                return false;
            }
            self.resume = None;
            return true;
        }
        if live {
            if view.synchronized {
                self.running_in = state.active_character.clone().filter(|_| view.running);
            }
        } else if state.reconnecting() && state.active_character == self.running_in {
            // The link dropped under a running assistant.
            self.resume = self.running_in.take();
        } else {
            // Logout, login screen, character select: nothing carries over.
            self.running_in = None;
        }
        false
    }
}
