use super::PeerManualEvent;
use crate::RemoteMotions;
use xlqy_core::{
    remote_presentation::{ManualPathRequest, ManualPlayerRun, ManualPlayerStand},
    MapCoord, WorldSnapshot,
};

pub(crate) fn run_event(
    world: &WorldSnapshot,
    actor_id: &str,
    destination: MapCoord,
    speed: u8,
) -> Option<PeerManualEvent> {
    let entity = world
        .entities
        .iter()
        .find(|entity| entity.id == actor_id && entity.kind == "player")?;
    (actor_id != format!("entity/player/{}", world.char.name)).then(|| {
        PeerManualEvent::Run(ManualPlayerRun {
            actor_id: actor_id.into(),
            map_id: world.char.map.clone(),
            destination,
            speed,
            mounted: matches!(entity.state, 4 | 5),
        })
    })
}

pub(crate) fn stand_event(
    world: &WorldSnapshot,
    actor_id: &str,
    position: MapCoord,
) -> Option<PeerManualEvent> {
    if actor_id == format!("entity/player/{}", world.char.name) {
        return None;
    }
    world
        .entities
        .iter()
        .any(|entity| entity.id == actor_id && entity.kind == "player")
        .then(|| {
            PeerManualEvent::Stand(ManualPlayerStand {
                actor_id: actor_id.into(),
                map_id: world.char.map.clone(),
                position,
            })
        })
}

pub(crate) fn apply_frame(
    world: &WorldSnapshot,
    remote: &mut RemoteMotions,
    events: Vec<PeerManualEvent>,
    now_ms: u64,
) -> Vec<ManualPathRequest> {
    let mut requests = Vec::new();
    for event in events {
        if let Some(request) = apply_event(world, remote, event, now_ms) {
            requests.push(request);
        }
    }
    requests.extend(remote.0.begin_deferred_manual_paths(now_ms));
    requests
}

/// Apply one wire event without dispatching a deferred path request. The
/// caller can first replay every event in transport order: a same-frame
/// reaffirmation may cancel the Run turn before its waypoint is reached.
pub(crate) fn apply_event(
    world: &WorldSnapshot,
    remote: &mut RemoteMotions,
    event: PeerManualEvent,
    now_ms: u64,
) -> Option<ManualPathRequest> {
    remote.0.set_map(&world.char.map);
    match event {
        PeerManualEvent::Run(run) => {
            let entity = world
                .entities
                .iter()
                .find(|entity| entity.id == run.actor_id);
            remote.0.apply_manual_run(run, entity, now_ms)
        }
        PeerManualEvent::Stand(stand) => {
            remote.0.apply_manual_stand(&stand, now_ms);
            None
        }
        PeerManualEvent::PathReply(reply) => {
            remote.0.apply_manual_path_reply(reply, now_ms);
            None
        }
    }
}
