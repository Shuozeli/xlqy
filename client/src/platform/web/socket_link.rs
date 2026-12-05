//! The game socket's engine link (`engine_wire::link`): reassembly of the
//! server's frames, the wire protocol agreed at the upgrade (the engine
//! envelope or plain), and fail-closed handling of a broken stream.
use std::cell::RefCell;

use engine_wire::link::{ClientLink, Received};
use engine_wire::protocol::Protocol;

use super::socket_send::send_raw;

/// Largest game frame body the browser accepts.
const MAX_FRAME_BODY: usize = 16 * 1024 * 1024;

thread_local! {
    static LINK: RefCell<ClientLink> = RefCell::new(ClientLink::new(Protocol::Engine, MAX_FRAME_BODY));
}

/// A fresh link: plain when a new connection starts, then the protocol the
/// server answered with once the socket opens.
pub(super) fn set_protocol(protocol: Protocol) {
    LINK.with(|link| *link.borrow_mut() = ClientLink::new(protocol, MAX_FRAME_BODY));
}

/// Adopt the opened socket's subprotocol (`selected`): the engine envelope,
/// which every server since 0.8.26 agrees to. `false` for an older server
/// (no subprotocol); there is no fallback to the old wire protocol.
pub(super) fn adopt_handshake(selected: &str) -> bool {
    let protocol = Protocol::from_handshake(Some(selected.as_bytes()));
    set_protocol(protocol);
    protocol.is_engine()
}

/// One game frame as the open socket sends it.
pub(super) fn outgoing(payload: &[u8]) -> Vec<u8> {
    LINK.with(|link| link.borrow().send(payload.to_vec()))
}

/// One WebSocket message from the server on `ws`: answers engine pings and
/// hands every game frame it completed to `dispatch`, in order (one game
/// write may be a batch of frames). A broken stream fails closed: the close
/// starts the normal reconnect.
pub(super) fn on_message(ws: &web_sys::WebSocket, message: &[u8], dispatch: impl Fn(&[u8])) {
    let fail = |reason: String| {
        web_sys::console::error_1(&format!("{reason}; closing the socket").into());
        let _ = ws.close();
    };
    let received = match LINK.with(|link| link.borrow_mut().receive(message)) {
        Ok(received) => received,
        Err(error) => return fail(error.to_string()),
    };
    for item in received {
        match item {
            Received::Reply(reply) => send_raw(ws, &reply),
            Received::Game(write) => {
                let Some(frames) = xlqy_wire::split_frames(&write) else {
                    return fail("malformed game write".into());
                };
                for frame in frames {
                    dispatch(frame);
                }
            }
        }
    }
}
