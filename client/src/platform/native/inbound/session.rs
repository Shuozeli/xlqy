use crate::SESSION_INBOX;

/// Session-flow frames (login result, refusals, character creation, kick).
/// The mapping is shared with every client in `xlqy_wire::session_link`.
pub(super) fn dispatch(event: &xlqy_wire::S2cKind) {
    if let Some(event) = xlqy_wire::session_link::session_event(event) {
        SESSION_INBOX.lock().unwrap().push(event);
    }
}
