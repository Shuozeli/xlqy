//! Platform side of the automatic reconnect (the session reducer decides,
//! see `xlqy_app::session`): the stalled-link check, the backoff timer and
//! the session announcements.

mod liveness;
mod stored_login;
#[cfg(test)]
mod tests;

use std::sync::Mutex;
use std::time::Duration;

pub(crate) use liveness::{displayed, stalled};
use xlqy_app::{SessionEffect, SessionEvent, SessionState};

static RECONNECT_DUE_AT: Mutex<Option<Duration>> = Mutex::new(None);
/// The resume token the connection being opened logs in with (in memory
/// only; `None` for a password login).
static PENDING_RESUME: Mutex<Option<xlqy_app::ResumeToken>> = Mutex::new(None);

/// The token the next login frame of this connection uses, if any.
pub(crate) fn pending_resume() -> Option<xlqy_app::ResumeToken> {
    PENDING_RESUME.lock().unwrap().clone()
}

/// Route an `S2cResumeToken` frame to the session; whether it was one.
pub(crate) fn receive_token(frame: &[u8]) -> bool {
    let Some(event) = xlqy_wire::resume_link::session_event_of_frame(frame) else {
        return false;
    };
    super::inbox::SESSION_INBOX.lock().unwrap().push(event);
    true
}

/// This frame's platform session events. A stalled link is closed first so
/// its interruption is handled in the same frame; a due backoff follows.
pub(crate) fn poll(
    now: Duration,
    session: &SessionState,
    close_if_stalled: fn(bool),
) -> Vec<SessionEvent> {
    close_if_stalled(session.reconnecting());
    let mut events = super::inbox::SESSION_INBOX
        .lock()
        .unwrap()
        .drain(..)
        .collect::<Vec<_>>();
    if take_due(&mut RECONNECT_DUE_AT.lock().unwrap(), now) {
        events.push(SessionEvent::ReconnectDue);
    }
    events
}

/// Session effects that are not transport commands.
pub(crate) fn apply(effect: SessionEffect, now: Duration) {
    match effect {
        SessionEffect::ScheduleReconnect(delay) => {
            *RECONNECT_DUE_AT.lock().unwrap() = Some(now + delay);
        }
        SessionEffect::Announce(text) => announce(&text),
        SessionEffect::PersistLogin {
            account,
            character,
            token,
        } => stored_login::save(&stored_login::StoredLogin {
            account,
            character,
            token,
        }),
        SessionEffect::ForgetLogin { token, revoke } => {
            let stored = stored_login::clear();
            if revoke {
                for token in token.iter().chain(stored.iter().filter(|s| Some(*s) != token.as_ref())) {
                    stored_login::revoke(token);
                }
            }
        }
        SessionEffect::Register {
            account,
            qq,
            password,
        } => super::account_service::register(&account, &qq, &password),
        _ => {}
    }
}

/// Whether the login screen offers 记住登录状态.
pub(crate) fn login_kept() -> bool {
    stored_login::offered()
}

/// Game start without startup credentials: resume a remembered login
/// (记住登录状态) or prefill the remembered account (记住用户名).
pub(crate) fn start_remembered(session: &mut SessionState) {
    if !stored_login::offered() {
        // A login an older offline page stored goes too.
        session.remember_login = false;
        stored_login::clear();
    }
    if let Some(login) = stored_login::load() {
        *session = login.session();
        if let SessionEffect::Connect { account, password, resume_token, .. } =
            session.remembered_login_connect()
        {
            connect(session, account, password, resume_token, crate::net::connect);
        }
        return;
    }
    if let Some(account) = crate::net::remembered_account() {
        session.account = account;
        session.remember_account = true;
    }
}

/// Cancel any pending reconnect backoff timer (e.g. on disconnect, cancel, or new login).
pub(crate) fn cancel_scheduled() {
    *RECONNECT_DUE_AT.lock().unwrap() = None;
}

/// Clear a stale reconnect timer when the session leaves the reconnect loop.
pub(crate) fn observe_event(event: &SessionEvent) {
    if matches!(
        event,
        SessionEvent::BackToLogin
            | SessionEvent::EnteredGame
            | SessionEvent::LoginFailed(_)
            | SessionEvent::Kicked(_)
            | SessionEvent::LogoutTimedOut
    ) {
        cancel_scheduled();
    }
}

/// Open the session connection. A reconnect keeps the last world on screen
/// under the standby until the new session's first world replaces it.
pub(crate) fn connect(
    session: &SessionState,
    account: String,
    password: String,
    resume_token: Option<xlqy_app::ResumeToken>,
    open: fn(String, String, Option<String>),
) {
    cancel_scheduled();
    // The new connection starts logging in, outside the world.
    super::send_gate::close();
    if !session.reconnecting() {
        *super::inbox::FBS_WORLD.lock().unwrap() = None;
    }
    *PENDING_RESUME.lock().unwrap() = resume_token;
    open(account, password, None);
}

fn take_due(due: &mut Option<Duration>, now: Duration) -> bool {
    if due.is_some_and(|at| now >= at) {
        *due = None;
        return true;
    }
    false
}

fn announce(text: &str) {
    #[cfg(target_arch = "wasm32")]
    web_sys::console::log_1(&format!("[session] {text}").into());
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("[session] {text}");
}
