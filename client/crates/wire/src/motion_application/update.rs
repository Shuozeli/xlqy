use xlqy_core::{
    ActorMotionPlan, ActorMotionStopped, ActorMotionTrack, ActorRunReaffirmed, WorldSnapshot,
};

fn known(world: &WorldSnapshot, id: &str, map: &str) -> bool {
    map == world.char.map
        && !map.is_empty()
        && ((!world.char.name.is_empty() && id == format!("entity/player/{}", world.char.name))
            || world.entities.iter().any(|entity| entity.id == id))
}

pub(crate) fn retain_known(world: &mut WorldSnapshot) {
    let local = format!("entity/player/{}", world.char.name);
    let mut ids: Vec<_> = world
        .entities
        .iter()
        .map(|entity| entity.id.as_str())
        .collect();
    ids.push(local.as_str());
    world.motion_versions.retain_actors(&ids);
}

pub(crate) fn apply_plan(world: &mut WorldSnapshot, plan: &ActorMotionPlan) -> bool {
    known(world, &plan.actor_id, &plan.map_id)
        && ActorMotionTrack::new(plan.clone(), 0).is_some()
        && world
            .motion_versions
            .accept_plan(&plan.actor_id, plan.movement_id)
}

pub(crate) fn apply_reaffirm(world: &mut WorldSnapshot, event: &ActorRunReaffirmed) -> bool {
    known(world, &event.actor_id, &event.map_id)
        && event.speed > 0
        && event.speed <= u16::from(xlqy_core::SOURCE_MAX_SPEED)
        && world.motion_versions.accept_reaffirm(
            &event.actor_id,
            event.movement_id,
            event.reaffirm_seq,
        )
}

pub(crate) fn apply_stop(world: &mut WorldSnapshot, stop: &ActorMotionStopped) -> bool {
    if !known(world, &stop.actor_id, &stop.map_id)
        || !world
            .motion_versions
            .accept_stop(&stop.actor_id, stop.movement_id)
    {
        return false;
    }
    if stop.actor_id == format!("entity/player/{}", world.char.name) {
        world.char.x = i64::from(stop.x);
        world.char.y = i64::from(stop.y);
    } else if let Some(entity) = world
        .entities
        .iter_mut()
        .find(|entity| entity.id == stop.actor_id)
    {
        entity.x = i64::from(stop.x);
        entity.y = i64::from(stop.y);
        entity.direction = i64::from(stop.direction);
        entity.state = 1;
    }
    true
}
