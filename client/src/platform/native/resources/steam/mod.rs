//! Binary game-transport path requests for Steam joins and private desktop
//! sockets. Neither mode may silently fall back to HTTP. Maps come from the
//! local package (`resources::fetch_map`), never from the transport. The
//! correlation itself is shared with the browser (`path_correlation`).

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use bevy::prelude::Vec2;
use xlqy_core::{remote_presentation::ManualPathRequest, PathResponse};
use xlqy_wire::ResourceErrorKind;

use crate::path_correlation;

static ORIGIN: LazyLock<Instant> = LazyLock::new(Instant::now);

fn now() -> Duration {
    ORIGIN.elapsed()
}

fn send(frame: &[u8]) -> bool {
    super::super::try_send_bytes(frame).is_ok()
}

pub(in crate::net) fn clear() {
    path_correlation::clear();
}

pub(in crate::net) fn fetch_path(map: &str, start: Vec2, end: Vec2, mounted: bool) {
    path_correlation::fetch_path(map, start, end, mounted, now(), send);
}

pub(in crate::net) fn fetch_remote_path(request: ManualPathRequest) {
    path_correlation::fetch_remote_path(request, now(), send);
}

pub(in crate::net) fn receive_path(request_id: u64, map: &str, path: PathResponse) {
    path_correlation::receive_path(request_id, map, path);
}

pub(in crate::net) fn receive_error(request_id: u64, map: &str, _kind: ResourceErrorKind) {
    path_correlation::receive_error(request_id, map);
}

pub(in crate::net) fn expire() {
    path_correlation::expire(now());
}
