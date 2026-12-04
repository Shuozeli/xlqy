//! Outbound game-socket frames: one size-prefixed FlatBuffers blob per
//! WebSocket message, plus the movement and portal command shortcuts. When
//! the server agreed to the engine envelope, every frame goes out inside it.
use std::cell::Cell;

use engine_wire::protocol::Protocol;

use super::WS;

thread_local! {
    /// The open socket's wire protocol: the engine envelope when the server
    /// agreed to its subprotocol at the upgrade, otherwise plain.
    static PROTOCOL: Cell<Protocol> = const { Cell::new(Protocol::Plain) };
}

pub(super) fn protocol() -> Protocol {
    PROTOCOL.with(Cell::get)
}

/// Set when a socket opens (from the subprotocol the server answered with)
/// and back to plain when a new connection starts.
pub(super) fn set_protocol(protocol: Protocol) {
    PROTOCOL.with(|cell| cell.set(protocol));
}

/// Send exactly one native size-prefixed FlatBuffers blob. WebSocket already
/// supplies message boundaries; adding another length would create a second
/// incompatible wire format.
pub fn send_bytes(payload: &[u8]) {
    WS.with(|w| {
        if let Some(ws) = w.borrow().as_ref() {
            send_on_socket(ws, payload);
        }
    });
}

pub fn try_send_bytes(payload: &[u8]) -> Result<(), &'static str> {
    WS.with(|slot| {
        let socket = slot.borrow();
        let socket = socket.as_ref().ok_or("socket-not-connected")?;
        if socket.ready_state() != web_sys::WebSocket::OPEN {
            return Err("socket-not-open");
        }
        let array = js_sys::Uint8Array::from(protocol().outgoing(payload.to_vec()).as_slice());
        socket
            .send_with_array_buffer(&array.buffer())
            .map_err(|_| "socket-send-failed")
    })
}

/// Send one game frame, inside the envelope when the socket speaks it.
pub(super) fn send_on_socket(ws: &web_sys::WebSocket, payload: &[u8]) {
    send_raw(ws, &protocol().outgoing(payload.to_vec()));
}

/// Send `frame` exactly as it is (an engine frame, such as a pong).
pub(super) fn send_raw(ws: &web_sys::WebSocket, frame: &[u8]) {
    if ws.ready_state() == web_sys::WebSocket::OPEN {
        let arr = js_sys::Uint8Array::from(frame);
        let _ = ws.send_with_array_buffer(&arr.buffer());
    }
}

pub fn send_run(x: u16, y: u16, dest_x: u16, dest_y: u16, speed: u8) {
    send_bytes(&xlqy_wire::encode_run(x, y, dest_x, dest_y, speed));
}

pub fn send_move(x: u16, y: u16) {
    send_bytes(&xlqy_wire::encode_move(x, y));
}

pub fn send_use_portal(portal_id: &str) {
    send_bytes(&xlqy_wire::encode_use_portal(portal_id));
}

pub fn send_stand(x: u16, y: u16, direction: u8) {
    send_bytes(&xlqy_wire::encode_stand(x, y, direction, 0, ""));
}
