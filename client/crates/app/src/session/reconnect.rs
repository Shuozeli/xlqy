//! Automatic reconnect after an unexpected disconnect.
//!
//! The source client reacts to `OnSocketClose` in game with
//! `KmGame::OnDisconnect`: it shows a reconnect message, sets `m_Relogin`,
//! reconnects and logs in again with the saved account, password and
//! character, then reports 「断线重连成功……」 (Main.cpp:320-378,
//! GameMain.cpp:2440-2448, 4397-4450). Like the source, this client retries
//! for as long as the game runs (a server restart included), with a backoff
//! of 0.5, 1, 2, 4 and 8 s, then every 10 s.
//!
//! A server that is restarted for an update says so with the close code
//! [`RESTART_CLOSE_CODE`]. It is back in a few seconds, so the first
//! [`RESTART_RETRIES`] attempts then follow each other quickly, and the
//! player reads that the server is updated instead of a broken connection.
//!
//! It does not keep the password: after a password login the server issues
//! a resume token (`S2cResumeToken`) that lives only in this state, and the
//! reconnect logs in with it. Only a real refusal (expired or revoked token,
//! wrong password, outdated client) or a kick returns to the login screen.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use super::{SessionEffect, SessionScreen, SessionState};

pub(super) const RECONNECTED: &str = "断线重连成功……";

/// Shown over the world while the reconnect runs.
pub fn reconnecting_text() -> String {
    xlqy_core::tr!("连接中断，正在重连…").into()
}

/// Shown instead after the server said that it is being restarted.
fn updating_text() -> String {
    xlqy_core::tr!("服务器更新中，正在重新连接…").into()
}

/// The status while an attempt runs: a start-up login with a remembered
/// token shows the normal login progress (nothing was interrupted); only a
/// real reconnect after the game had been connected shows the reconnect.
pub(super) fn attempt_text(state: &SessionState) -> String {
    if state.auto_login {
        xlqy_core::tr!("正在登录服务器，请稍等………").into()
    } else if state.restart_retries > 0 {
        updating_text()
    } else {
        reconnecting_text()
    }
}

/// The close code of a server that is restarted (RFC 6455 "Service Restart").
pub const RESTART_CLOSE_CODE: u16 = 1012;
/// Quick attempts after a restart was announced: about half a minute.
pub(super) const RESTART_RETRIES: u8 = 40;

/// Half a second to a second, another time for every player and attempt: they
/// all lost the server at the same moment and must not all come back at one.
fn restart_delay(state: &SessionState) -> Duration {
    let mut hasher = DefaultHasher::new();
    let token = state.resume_token.as_ref().map(|token| &token.0);
    (token, &state.account, state.restart_retries).hash(&mut hasher);
    RECONNECT_FIRST_DELAY + Duration::from_millis(hasher.finish() % 500)
}

/// First wait before reconnecting; each failed attempt doubles it.
pub const RECONNECT_FIRST_DELAY: Duration = Duration::from_millis(500);
/// The longest wait between two attempts.
pub const RECONNECT_MAX_DELAY: Duration = Duration::from_secs(10);

/// The engine's reconnect backoff with the source timings.
const BACKOFF: engine_client::reconnect::Backoff =
    engine_client::reconnect::Backoff::new(RECONNECT_FIRST_DELAY, RECONNECT_MAX_DELAY);

/// Wait before reconnect attempt number `attempt` (0-based).
pub fn reconnect_delay(attempt: u8) -> Duration {
    BACKOFF.delay(u32::from(attempt))
}

/// Whether the session still holds a way to log in again by itself.
fn can_log_in_again(state: &SessionState) -> bool {
    state.resume_token.is_some() || !state.password.is_empty()
}

/// The connection dropped or an attempt failed: schedule the next attempt
/// or, outside a game session, report the loss.
pub(super) fn interrupt(state: &mut SessionState) -> Vec<SessionEffect> {
    // With a resume token the lobby screens reconnect too: the player never
    // logs in again by hand after a server restart.
    let lobby = state.resume_token.is_some()
        && matches!(
            state.screen,
            SessionScreen::CharacterSelect
                | SessionScreen::CharacterCreate
                | SessionScreen::EnteringGame
        );
    let in_session = state.screen == SessionScreen::Game || state.reconnecting() || lobby;
    let eligible = can_log_in_again(state)
        && in_session
        && (state.active_character.is_some() || state.resume_token.is_some());
    if !eligible {
        // Main.cpp:540-542: a login whose connection fails reports the
        // server as unreachable. The remake has one server, so "请选择连接
        // 其它的服务器" becomes "请稍后再试" (docs/parity-audit SYS-14).
        let login_failed = state.screen == SessionScreen::Connecting && !state.reconnecting();
        super::update::lose_connection(state);
        if login_failed {
            state.status =
                xlqy_core::tr!("连接失败，这个服务器可能正在维护中，请稍后再试。").into();
        }
        return Vec::new();
    }
    if state.screen == SessionScreen::Game {
        state.in_world = true;
    }
    state.screen = SessionScreen::Connecting;
    state.status = attempt_text(state);
    let delay = if state.restart_retries > 0 {
        let delay = restart_delay(state);
        state.restart_retries -= 1;
        // The usual waits start when these attempts are used up.
        state.reconnect_attempts = 1;
        delay
    } else {
        let delay = reconnect_delay(state.reconnect_attempts);
        state.reconnect_attempts = state.reconnect_attempts.saturating_add(1);
        delay
    };
    vec![SessionEffect::ScheduleReconnect(delay)]
}

/// The backoff elapsed: connect again unless the reconnect ended meanwhile.
pub(super) fn due(state: &SessionState) -> Vec<SessionEffect> {
    if !state.reconnecting() || state.screen != SessionScreen::Connecting {
        return Vec::new();
    }
    vec![SessionEffect::Connect {
        account: state.account.clone(),
        password: state.password.clone(),
        remember_account: state.remember_account,
        resume_token: state.resume_token.clone(),
    }]
}

/// A refusal during a reconnect while the server still releases the old
/// session of the same account is one more failed attempt, not a final
/// failure. Returns `None` for every other case.
pub(super) fn retry_refusal(state: &mut SessionState, reason: &str) -> Option<Vec<SessionEffect>> {
    let message = super::source_failure_message(reason);
    let releasing = [message.as_str(), reason.trim()]
        .into_iter()
        .any(|text| matches!(text, "您要登录的帐号已经在线" | "角色已经在线"));
    if !state.reconnecting() || !releasing {
        return None;
    }
    // Interrupting a remembered login keeps it running like a reconnect.
    let mut effects = vec![SessionEffect::Disconnect];
    effects.extend(interrupt(state));
    Some(effects)
}

/// The server issued a resume token: keep it and forget the password.
pub(super) fn token_issued(state: &mut SessionState, token: super::ResumeToken) {
    if token.0.is_empty() || state.screen == SessionScreen::Login {
        return;
    }
    state.resume_token = Some(token);
    state.password.clear();
}

/// The game was entered (a login, a reconnect or a remembered login).
pub(super) fn entered(state: &mut SessionState) -> Vec<SessionEffect> {
    let mut effects = Vec::new();
    if state.reconnecting() && !state.auto_login {
        state.status = RECONNECTED.into();
        effects.push(SessionEffect::Announce(RECONNECTED.into()));
    } else {
        state.status.clear();
    }
    state.reconnect_attempts = 0;
    state.auto_login = false;
    if let (true, Some(token), Some(character)) = (
        state.remember_login,
        state.resume_token.clone(),
        state.active_character.clone(),
    ) {
        effects.push(SessionEffect::PersistLogin {
            account: state.account.clone(),
            character,
            token,
        });
    }
    effects
}

/// Forget the login on this device (and, with `revoke`, on the server).
pub(super) fn forget(state: &mut SessionState, revoke: bool) -> SessionEffect {
    state.auto_login = false;
    SessionEffect::ForgetLogin {
        token: state.resume_token.take(),
        revoke,
    }
}
