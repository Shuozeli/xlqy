//! Native receive path for the existing size-prefixed FlatBuffers protocol.
//! No browser or JSON gameplay boundary is involved.

mod action;
mod assistant;
mod events;
mod movement;
mod ranking;
mod session;
mod world;

pub(super) use session::begin_connection;
pub(super) use world::entered_world;

pub(super) fn dispatch_s2c(frame: &[u8]) {
    let event = xlqy_wire::decode_s2c(frame);
    match event {
        event @ (xlqy_wire::S2cKind::LoginOk(_)
        | xlqy_wire::S2cKind::CreateCharResult { .. }
        | xlqy_wire::S2cKind::LoginFail(_)
        | xlqy_wire::S2cKind::SelectCharFail(_)
        | xlqy_wire::S2cKind::DeleteCharResult { .. }
        | xlqy_wire::S2cKind::Kick(_)) => session::dispatch(&event),
        xlqy_wire::S2cKind::Catalogue(items, skills, visuals, query, recipes) => {
            world::catalogue(items, skills, visuals, query, recipes)
        }
        xlqy_wire::S2cKind::World(snapshot) => world::snapshot(snapshot),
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
        // 日志 and 挂机 frames feed the shared core reducer.
        xlqy_wire::S2cKind::Other(kind) if crate::runtime::inbox::receive_other(kind, frame) => {}
        other => events::dispatch(other),
    }
}
