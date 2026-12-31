//! Coming back after a lost connection, and the remembered login.

use std::sync::Mutex;
use std::time::Duration;
use xlqy_app::{ResumeToken, SessionEffect, SessionEvent, SessionState, StoredLogin};

static RECONNECT_DUE_AT: Mutex<Option<Duration>> = Mutex::new(None);

pub(crate) fn receive_token(frame: &[u8]) -> bool {
    let Some(event) = xlqy_wire::resume_link::session_event_of_frame(frame) else {
        return false;
    };
    super::inbox::SESSION_INBOX.lock().unwrap().push(event);
    true
}

pub(crate) fn poll(now: Duration) -> Vec<SessionEvent> {
    let mut events = super::inbox::SESSION_INBOX
        .lock()
        .unwrap()
        .drain(..)
        .collect::<Vec<_>>();
    let mut due = RECONNECT_DUE_AT.lock().unwrap();
    if due.is_some_and(|at| now >= at) {
        *due = None;
        events.push(SessionEvent::ReconnectDue);
    }
    events
}

pub(crate) fn cancel_scheduled() {
    *RECONNECT_DUE_AT.lock().unwrap() = None;
}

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

pub(crate) fn load_stored() -> Option<StoredLogin> {
    let raw = crate::net::read_stored_login_raw()?;
    StoredLogin::decode(&raw)
}

pub(crate) fn save_stored(login: &StoredLogin) {
    crate::net::write_stored_login_raw(Some(&login.encode()));
}

pub(crate) fn clear_stored() -> Option<ResumeToken> {
    let prev = load_stored().map(|l| l.token);
    crate::net::write_stored_login_raw(None);
    prev
}

pub(crate) fn revoke_token(token: &ResumeToken) {
    let frame = xlqy_wire::resume_link::encode_revoke(&token.0);
    let _ = crate::net::try_send_bytes(&frame);
}

pub(crate) fn apply(effect: SessionEffect, now: Duration) {
    match effect {
        SessionEffect::ScheduleReconnect(delay) => {
            *RECONNECT_DUE_AT.lock().unwrap() = Some(now + delay);
        }
        SessionEffect::Announce(text) => {
            // The only announcement: the link is back.
            crate::error_report::note(crate::error_report::Topic::Connection, "resumed");
            crate::client_log::record(&format!("[session] {text}"));
        }
        SessionEffect::PersistLogin {
            account,
            character,
            token,
        } => save_stored(&StoredLogin {
            account,
            character,
            token,
        }),
        SessionEffect::ForgetLogin { token, revoke } => {
            let stored = clear_stored();
            if revoke {
                for tok in token
                    .iter()
                    .chain(stored.iter().filter(|s| Some(*s) != token.as_ref()))
                {
                    revoke_token(tok);
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn start_remembered(session: &mut SessionState) {
    if let Some(login) = load_stored() {
        *session = login.session();
        if let SessionEffect::Connect {
            account,
            password,
            resume_token,
            ..
        } = session.remembered_login_connect()
        {
            cancel_scheduled();
            super::send_gate::close();
            *super::inbox::FBS_WORLD.lock().unwrap() = None;
            super::inbox::FBS_WORLD_REVISION.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            crate::net::connect(account, password, resume_token);
        }
        return;
    }
    if let Some(account) = crate::net::remembered_account() {
        session.account = account;
        session.remember_account = true;
    }
}
