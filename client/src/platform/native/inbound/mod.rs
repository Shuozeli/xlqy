//! Native receive adapter for the size-prefixed FlatBuffers protocol.
//! Delegates shared gameplay dispatch to `crate::runtime::inbound`.

mod movement;
mod session;

use std::sync::atomic::{AtomicBool, Ordering};

use crate::runtime::inbound::{self, InboundTransport};

pub(super) use session::begin_connection;

/// This connection has not delivered its first world yet. That world always
/// places the player, also after a reconnect that kept the last picture.
static AWAITING_WORLD: AtomicBool = AtomicBool::new(true);

pub(super) fn expect_first_world() {
    AWAITING_WORLD.store(true, Ordering::Release);
}

pub(in crate::net) fn entered_world() -> bool {
    !AWAITING_WORLD.load(Ordering::Acquire)
}

fn log_stderr(line: &str) {
    eprintln!("{line}");
}

const TRANSPORT: InboundTransport = InboundTransport {
    send: super::send_bytes,
    try_send: super::try_send_bytes,
    log: log_stderr,
    on_live: || {},
    sit_action: movement::SIT_ACTION,
};

pub(super) fn dispatch_s2c(frame: &[u8]) {
    let event = xlqy_wire::decode_s2c(frame);
    match event {
        event @ (xlqy_wire::S2cKind::LoginOk(_)
        | xlqy_wire::S2cKind::CreateCharResult { .. }
        | xlqy_wire::S2cKind::LoginFail(_)
        | xlqy_wire::S2cKind::SelectCharFail(_)
        | xlqy_wire::S2cKind::DeleteCharResult { .. }
        | xlqy_wire::S2cKind::Kick(_)) => session::dispatch(&event),
        xlqy_wire::S2cKind::World(snapshot) => {
            let first_world = AWAITING_WORLD.swap(false, Ordering::AcqRel);
            inbound::apply_world_snapshot(snapshot, first_world, TRANSPORT.on_live);
        }
        // Maps come from the local package and paths only as correlated
        // replies; an unrequested frame must not replace the scene.
        xlqy_wire::S2cKind::MapResource(_) | xlqy_wire::S2cKind::PathResponse(_) => {}
        xlqy_wire::S2cKind::CorrelatedPathResponse {
            request_id,
            map,
            path,
        } => super::resources::socket_paths::receive_path(request_id, &map, path),
        xlqy_wire::S2cKind::ResourceError {
            request_id,
            map,
            kind,
        } => super::resources::socket_paths::receive_error(request_id, &map, kind),
        other => inbound::dispatch_event(other, frame, &TRANSPORT),
    }
}
