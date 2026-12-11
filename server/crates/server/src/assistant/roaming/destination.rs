use crate::{assistant::Phase, world::World};
use rand::Rng;
use xlqy3_shared::models::{EntityState, PlayerState};

/// Source RandomMove destination ownership; never reuse target pursuit's
/// navigation destination. Remember a fresh sample even if the city gate or
/// subsequent path planning rejects it. The NPC spawn sampler stays separate.
pub(in crate::assistant) fn destination(
    player: &PlayerState,
    world: &mut World,
    run_id: u64,
    revision: u64,
    rng: &mut impl Rng,
) -> Result<(u16, u16), &'static str> {
    let runtime = world
        .assistant_runtimes
        .get_mut(&player.name)
        .ok_or("assistant-runtime-missing")?;
    if runtime.phase == Phase::Idle || runtime.run_id != run_id || runtime.revision != revision {
        return Err("stale-assistant-roam");
    }
    if matches!(
        player.actor.entity_state,
        EntityState::Run | EntityState::MountedRun
    ) {
        // This branch does not call AutoMount, resample, or recheck IsInCity.
        return Ok(runtime.last_random_destination);
    }
    let sampled = world
        .data
        .passability
        .sample_assistant_destination(&player.location.map, rng)
        .ok_or("roam-destination-unavailable")?;
    runtime.last_random_destination = sampled;
    // Assistant.cpp::RandomMove stores m_RandomX/Y before the IsInCity check,
    // but only calls DoRun when that freshly sampled point is outside the city.
    if world
        .data
        .passability
        .source_city_contains(&player.location.map, sampled.0, sampled.1)
    {
        return Err("roam-destination-city");
    }
    Ok(sampled)
}
