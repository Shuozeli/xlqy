use std::time::{Duration, Instant};
use xlqy3_shared::models::{EntityState, PlayerState, SkillReleaseTail};

// Selected six player forms: 时间/法术=0; NextFrame advances on timer++ > 0,
// i.e. two 40ms ticks. OnMagic releases at N-3 and stands when N-1 wraps to 0.
const SOURCE_RELEASE_TAIL: Duration = Duration::from_millis(3 * 2 * 40);

pub(in crate::session) fn begin(player: &mut PlayerState, now: Instant) {
    player.actor.entity_state = EntityState::Magic;
    player.cast.skill_release_tail = Some(SkillReleaseTail {
        map_id: player.location.map.clone(),
        ends_at: now + SOURCE_RELEASE_TAIL,
    });
}

/// Expire only the current actor tail. Interrupted/map-stale timers cannot
/// stand a dead actor, erase a new preparation, or affect released projectiles.
pub(in crate::session) fn finish_due(player: &mut PlayerState, now: Instant) -> bool {
    let Some(tail) = &player.cast.skill_release_tail else {
        return false;
    };
    if player.actor.dead
        || player.actor.entity_state != EntityState::Magic
        || player.location.map != tail.map_id
        || player.cast.pending_skill_cast.is_some()
    {
        player.cast.skill_release_tail = None;
        return false;
    }
    if now < tail.ends_at {
        return false;
    }
    player.cast.skill_release_tail = None;
    crate::movement::stand(player, player.location.move_direction);
    player.actor.entity_state = EntityState::Stand;
    true
}
