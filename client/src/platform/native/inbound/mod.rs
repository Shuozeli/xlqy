//! Native receive path for the existing size-prefixed FlatBuffers protocol.
//! No browser or JSON gameplay boundary is involved.

mod action;
mod assistant;
mod events;
mod movement;
mod ranking;
mod session;
mod world;

pub(super) fn dispatch_s2c(frame: &[u8]) {
    let event = xlqy_wire::decode_s2c(frame);
    match event {
        event @ (xlqy_wire::S2cKind::LoginOk(_)
        | xlqy_wire::S2cKind::CreateCharResult { .. }
        | xlqy_wire::S2cKind::LoginFail(_)
        | xlqy_wire::S2cKind::SelectCharFail(_)
        | xlqy_wire::S2cKind::DeleteCharResult { .. }
        | xlqy_wire::S2cKind::Kick(_)) => session::dispatch(&event),
        xlqy_wire::S2cKind::ActionResult(ref outcome)
            if outcome.kind == xlqy_wire::session_link::ACTION_KIND_TRUST_MANAGE =>
        {
            session::dispatch(&event)
        }
        xlqy_wire::S2cKind::Catalogue(items, skills, visuals, query, recipes) => {
            world::catalogue(items, skills, visuals, query, recipes)
        }
        xlqy_wire::S2cKind::World(snapshot) => world::snapshot(snapshot),
        xlqy_wire::S2cKind::MapResource(resource) => {
            // Binary modes load maps from the local package; an unrequested
            // transport map frame must not replace the scene.
            if super::resources::binary_resource_mode() {
                return;
            }
            *crate::MAP_INBOX.lock().unwrap() = Some(*resource);
        }
        xlqy_wire::S2cKind::PathResponse(path) => {
            if super::resources::binary_resource_mode() {
                return;
            }
            *crate::PATH_INBOX.lock().unwrap() = Some(path);
        }
        xlqy_wire::S2cKind::CorrelatedPathResponse {
            request_id,
            map,
            path,
        } => {
            if super::resources::binary_resource_mode() {
                super::resources::steam::receive_path(request_id, &map, path);
            }
        }
        xlqy_wire::S2cKind::ResourceError {
            request_id,
            map,
            kind,
        } => {
            if super::resources::binary_resource_mode() {
                super::resources::steam::receive_error(request_id, &map, kind);
            }
        }
        // 日志 and 挂机 frames feed the shared core reducer.
        xlqy_wire::S2cKind::Other(kind) if crate::runtime::inbox::receive_other(kind, frame) => {}
        other => events::dispatch(other),
    }
}
