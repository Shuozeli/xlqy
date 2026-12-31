//! Messages to the server.

use std::sync::atomic::Ordering;

use super::{
    socket::{OutboundCmd, ACTIVE_SOCKET, OPEN},
    CATALOGUE,
};

pub fn try_send_bytes(payload: &[u8]) -> Result<(), &'static str> {
    if !crate::runtime::send_gate::admits(payload) {
        return Err("command-outside-its-phase");
    }
    let guard = ACTIVE_SOCKET.lock().unwrap();
    let sock = guard.as_ref().ok_or("socket-not-connected")?;
    if sock.state.load(Ordering::Acquire) != OPEN || sock.cancelled.load(Ordering::Acquire) {
        return Err("socket-not-open");
    }
    sock.tx
        .try_send(OutboundCmd::Frame(payload.to_vec()))
        .map_err(|_| "socket-send-failed")
}

pub fn send_bytes(payload: &[u8]) {
    let _ = try_send_bytes(payload);
}

pub fn send_run(x: u16, y: u16, dest_x: u16, dest_y: u16, speed: u8) {
    send_bytes(&xlqy_wire::encode_run(x, y, dest_x, dest_y, speed));
}

pub fn send_move(x: u16, y: u16) {
    send_bytes(&xlqy_wire::encode_move(x, y));
}

pub fn send_stand(x: u16, y: u16, direction: u8) {
    send_bytes(&xlqy_wire::encode_stand(x, y, direction, 0, ""));
}

pub fn send_use_portal(portal_id: &str) {
    send_bytes(&xlqy_wire::encode_use_portal(portal_id));
}

pub fn send_set_locale(locale: xlqy_core::i18n::Locale) {
    xlqy_core::i18n::set_ui_locale(locale);
    // Names a catalogue only when it is already in this language.
    let cat_hash = CATALOGUE.hash(locale);
    send_bytes(&xlqy_wire::i18n_link::encode_set_locale_with_catalogue(
        locale, cat_hash,
    ));
}
