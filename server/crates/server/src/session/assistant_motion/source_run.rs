use crate::effects::{TIMER_FAINT, TIMER_FIXUP};
use std::time::Instant;
use xlqy3_shared::models::{EntityState, PlayerState};

/// KmNpc::DoRun allows cancelling preparation while m_Delay >0, but rejects
/// movement once the release animation has started (NPC_MAGIC && m_Delay==0).
/// PendingSkillCast.ready_at is the authoritative preparation deadline.
pub(super) fn allowed(player: &PlayerState, now: Instant) -> bool {
    !player.actor.dead
        && !matches!(
            player.actor.entity_state,
            EntityState::Dead | EntityState::Jump
        )
        && player.effects.timers[TIMER_FIXUP] <= 0
        && player.effects.timers[TIMER_FAINT] <= 0
        && (player.actor.entity_state != EntityState::Magic
            || player
                .cast
                .pending_skill_cast
                .as_ref()
                .is_some_and(|cast| cast.ready_at > now))
}
