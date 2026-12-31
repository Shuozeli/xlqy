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
//! assistant. A manual stop counts from the click on, whether or not the
//! server has answered it: a click just before or during the disconnect is
//! remembered, nothing starts again, and a run the server still has after
//! the reconnect is stopped. Any logout, a return to the login screen, a kick, a final login refusal and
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
    /// New settings are on their way; a start waits for them.
    pub saving: bool,
    /// The run's revision: every start and stop raises it.
    pub revision: u64,
}

/// What the platform sends now, with the view's run and revisions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AssistantOrder {
    Start,
    Stop,
}

/// What the player asked for and the server has not confirmed yet.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum AssistantAsked {
    #[default]
    Nothing,
    Start,
    Stop,
}

/// Remembers a run the connection dropped under until the reconnect resumes
/// it, and the last click on the run control until the server confirms it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AssistantResume {
    /// The character last seen with a running assistant in a live game.
    running_in: Option<String>,
    /// The character whose interrupted run waits for the reconnect.
    resume: Option<String>,
    asked: AssistantAsked,
    /// The character that was asked for it.
    asked_in: Option<String>,
    /// The start belongs to an interrupted run, not to a click.
    resuming: bool,
    /// `asked` still has to go out on this connection.
    due: bool,
    /// A start went out on this connection at this revision, which has not
    /// changed since.
    starting: Option<u64>,
    /// The request id of the last order.
    request: u64,
}

impl AssistantResume {
    /// Nothing to resume.
    pub const fn new() -> Self {
        Self {
            running_in: None,
            resume: None,
            asked: AssistantAsked::Nothing,
            asked_in: None,
            resuming: false,
            due: false,
            starting: None,
            request: 0,
        }
    }

    /// The character waiting for its run to resume, if any.
    pub fn pending_character(&self) -> Option<&str> {
        self.resume.as_deref()
    }

    /// What the run control shows as under way.
    pub fn asked(&self) -> AssistantAsked {
        if self.resume.is_some() {
            AssistantAsked::Start
        } else {
            self.asked
        }
    }

    /// The player's click on the run control; [`Self::follow`] sends it.
    /// A second click for the same thing changes nothing.
    pub fn press(&mut self, start: bool, state: &SessionState, view: AssistantResumeView) {
        let asked = match (start, self.asked()) {
            (true, AssistantAsked::Nothing) if view.can_start => AssistantAsked::Start,
            (false, AssistantAsked::Start) => AssistantAsked::Stop,
            (false, AssistantAsked::Nothing) if view.running => AssistantAsked::Stop,
            _ => return,
        };
        self.resume = None;
        self.running_in = None;
        self.asked = asked;
        self.resuming = false;
        self.asked_in = state.active_character.clone();
        self.due = true;
    }

    /// The order from [`Self::follow`] went out as `request`.
    pub fn sent(&mut self, request: u64) {
        self.request = request;
    }

    /// The server's answer to `request` (0 is accepted). After a refusal of
    /// the last order the control works again.
    pub fn answered(&mut self, request: u64, kind: u8) {
        if kind == 0 || request != self.request || self.due {
            return;
        }
        self.asked = AssistantAsked::Nothing;
        self.starting = None;
    }

    /// Follow the session and its assistant status; call every frame (and
    /// whenever the session changes). Returns what the platform sends now.
    pub fn follow(
        &mut self,
        state: &SessionState,
        view: AssistantResumeView,
    ) -> Option<AssistantOrder> {
        let live = state.screen == SessionScreen::Game
            && !state.reconnecting()
            && state.pending_logout.is_none();
        let character = match self.asked {
            AssistantAsked::Nothing => &self.resume,
            _ => &self.asked_in,
        };
        if character.is_some()
            && (state.screen == SessionScreen::Login
                || state.pending_logout.is_some()
                || state.active_character != *character)
        {
            *self = Self::new();
            return None;
        }
        if !live {
            self.interrupted(state);
            return None;
        }
        // Back in game before the new session's assistant status arrived
        // (the platform clears it at the drop).
        if !view.synchronized {
            return None;
        }
        if view.running || self.starting.is_some_and(|sent| sent != view.revision) {
            self.starting = None;
            // Running, or already ended again.
            if self.asked == AssistantAsked::Start && !self.due {
                self.asked = AssistantAsked::Nothing;
            }
        }
        if self.resume.is_some() {
            if view.running || view.can_start {
                self.resume = None;
                self.asked = AssistantAsked::Start;
                self.resuming = true;
                self.asked_in = state.active_character.clone();
                self.due = true;
            } else {
                return None;
            }
        }
        match self.asked {
            AssistantAsked::Start if view.running => self.asked = AssistantAsked::Nothing,
            AssistantAsked::Start if self.due && view.can_start && !view.saving => {
                self.due = false;
                self.starting = Some(view.revision);
                return Some(AssistantOrder::Start);
            }
            AssistantAsked::Stop if view.running && self.due => {
                self.due = false;
                return Some(AssistantOrder::Stop);
            }
            // Stopped, and no start of ours is still on its way.
            AssistantAsked::Stop if !view.running && self.starting.is_none() => {
                self.asked = AssistantAsked::Nothing;
            }
            _ => {}
        }
        self.running_in = state
            .active_character
            .clone()
            .filter(|_| view.running && self.asked == AssistantAsked::Nothing);
        None
    }

    /// Not in a live game: remember what the drop interrupted.
    fn interrupted(&mut self, state: &SessionState) {
        self.starting = None;
        // The next session does not know what was sent on this one.
        self.due = self.asked == AssistantAsked::Stop;
        if self.resume.is_some() || self.asked == AssistantAsked::Stop {
            return;
        }
        let run = match self.asked {
            // The player's own start is not repeated later by itself.
            AssistantAsked::Start => self.asked_in.take().filter(|_| self.resuming),
            _ => self.running_in.take(),
        };
        self.asked = AssistantAsked::Nothing;
        // Logout, login screen, character select: nothing carries over.
        if state.reconnecting() && state.active_character == run {
            self.resume = run;
        }
    }
}
