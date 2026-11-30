//! Correlated FindPath requests over the open game socket.
//!
//! Used by every binary transport: Steam joins and private desktop sockets
//! (native) and the browser/Electron WebSocket (wasm). Each request carries a
//! request id; a reply is accepted only for the same map and destination, a
//! lost or late one expires, and a failure is delivered as the empty source
//! FindPath failure reply. No transport falls back to the HTTP `/path` route.
//! Times are monotonic offsets from a transport-chosen origin.

mod state;

use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use bevy::prelude::Vec2;
use state::{PathDestination, PendingState};
use xlqy_core::{
    remote_presentation::{ManualPathReply, ManualPathRequest},
    MapCoord, PathResponse,
};

use crate::{MovementTransportEvent, MOVEMENT_TRANSPORT_INBOX, PATH_INBOX};

static PENDING: LazyLock<Mutex<PendingState>> =
    LazyLock::new(|| Mutex::new(PendingState::default()));

/// Forget every outstanding request (the socket closed).
pub(crate) fn clear() {
    *PENDING.lock().unwrap() = PendingState::default();
}

/// Ask for the owner's route; the reply lands in `PATH_INBOX`.
pub(crate) fn fetch_path(
    map: &str,
    start: Vec2,
    end: Vec2,
    mounted: bool,
    now: Duration,
    send: impl FnOnce(&[u8]) -> bool,
) {
    let point = |value: Vec2| {
        (
            xlqy_core::source_coordinate(value.x),
            xlqy_core::source_coordinate(value.y),
        )
    };
    let (start, end) = (point(start), point(end));
    let destination = PathDestination::Local {
        map: map.into(),
        end: MapCoord {
            x: i32::from(end.0),
            y: i32::from(end.1),
        },
    };
    send_path(destination, start, end, (mounted, false), now, send);
}

/// Resolve a peer's legacy manual Run; the reply joins the movement inbox.
pub(crate) fn fetch_remote_path(
    request: ManualPathRequest,
    now: Duration,
    send: impl FnOnce(&[u8]) -> bool,
) {
    let coordinates = [
        request.start.x,
        request.start.y,
        request.destination.x,
        request.destination.y,
    ]
    .map(u16::try_from);
    let [Ok(start_x), Ok(start_y), Ok(end_x), Ok(end_y)] = coordinates else {
        finish_path(PathDestination::Remote(request), None);
        return;
    };
    let mounted = request.mounted;
    send_path(
        PathDestination::Remote(request),
        (start_x, start_y),
        (end_x, end_y),
        (mounted, true),
        now,
        send,
    );
}

fn send_path(
    destination: PathDestination,
    start: (u16, u16),
    end: (u16, u16),
    (mounted, strict_source): (bool, bool),
    now: Duration,
    send: impl FnOnce(&[u8]) -> bool,
) {
    // Source FindPath has no zero-length route; the server refuses it too.
    if start == end && matches!(destination, PathDestination::Local { .. }) {
        finish_path(destination, None);
        return;
    }
    let Some(request_id) = PENDING
        .lock()
        .unwrap()
        .reserve_path(destination.clone(), now)
    else {
        finish_path(destination, None);
        return;
    };
    let frame = xlqy_wire::encode_path_request(
        request_id,
        destination.map(),
        start,
        end,
        mounted,
        strict_source,
    );
    if !send(&frame) {
        let failed = PENDING
            .lock()
            .unwrap()
            .take_path(request_id, destination.map(), None);
        if let Some(destination) = failed {
            finish_path(destination, None);
        }
    }
}

/// A correlated `S2cPathResponse`.
pub(crate) fn receive_path(request_id: u64, map: &str, path: PathResponse) {
    let destination = PENDING
        .lock()
        .unwrap()
        .take_path(request_id, map, Some(path.request_end));
    if let Some(destination) = destination {
        finish_path(destination, Some(path));
    }
}

/// A correlated `S2cResourceError` (no path, rate limited, wrong map).
pub(crate) fn receive_error(request_id: u64, map: &str) {
    let failed = PENDING.lock().unwrap().take_path(request_id, map, None);
    if let Some(destination) = failed {
        finish_path(destination, None);
    }
}

/// Fail every request older than the timeout.
pub(crate) fn expire(now: Duration) {
    let expired = PENDING.lock().unwrap().expire(now);
    for destination in expired {
        finish_path(destination, None);
    }
}

fn finish_path(destination: PathDestination, path: Option<PathResponse>) {
    match destination {
        PathDestination::Local { end, .. } => {
            let path = path.unwrap_or_else(|| PathResponse {
                request_end: end,
                effective_end: end,
                ..Default::default()
            });
            *PATH_INBOX.lock().unwrap() = Some(path);
        }
        PathDestination::Remote(request) => {
            MOVEMENT_TRANSPORT_INBOX
                .lock()
                .unwrap()
                .push(MovementTransportEvent::PeerManual(
                    crate::movement_sync::peer_manual_path::PeerManualEvent::PathReply(
                        ManualPathReply { request, path },
                    ),
                ));
        }
    }
}

#[cfg(test)]
mod tests;
