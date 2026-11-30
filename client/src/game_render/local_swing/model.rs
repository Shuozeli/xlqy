//! Pure swing decisions: whether a click starts a local swing, which source
//! clip it plays, and when its hit frame is reached.

use bevy::prelude::Vec2;

/// `KmNpc::OnAttack` sets `m_AttackTimer = 15` NPC ticks (40 ms each) when a
/// swing ends; `DoAttack` refuses a new swing until it runs out.
pub(crate) const ATTACK_TIMER_MS: u64 = 15 * 40;

/// Local state a click is checked against (`KmNpc::DoAttack` guards).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SwingRequest {
    /// NPC_STAND / NPC_RUN only: no running swing, cast, jump or expression.
    pub idle: bool,
    pub mounted: bool,
    pub dead: bool,
    pub cooled_down: bool,
    pub actor: Vec2,
    /// The live target position; `None` when it is gone or dead.
    pub target: Option<Vec2>,
    pub roll: u32,
}

/// The source clip and direction of a swing started locally, or `None` when
/// the original client would not attack (the server still decides).
pub(crate) fn plan(request: SwingRequest) -> Option<(&'static str, u8)> {
    if !request.idle || request.mounted || request.dead || !request.cooled_down {
        return None;
    }
    let target = request.target?;
    if !crate::movement_sync::pending_action_in_range(
        "attack",
        (request.actor.x, request.actor.y),
        (target.x, target.y),
    ) {
        return None;
    }
    // `KmNpc::AttackObject`: `GmRandom(13, 14)` picks 攻01 or 攻02.
    let action = if request.roll % 2 == 0 {
        "攻01"
    } else {
        "攻02"
    };
    let delta = target - request.actor;
    Some((
        action,
        xlqy_core::source_direction_from_vector(delta.x, delta.y),
    ))
}

/// `KmNpc::OnAttack` hits when `m_Frame == m_DirFrm - 3` (or at once for an
/// empty clip).
pub(crate) fn hit_frame(frames: usize) -> usize {
    frames.saturating_sub(3)
}

/// Whether `elapsed_ms` into the clip has reached its hit frame.
pub(crate) fn hit_due(frames: usize, frame_ms: u64, elapsed_ms: u64) -> bool {
    elapsed_ms >= hit_frame(frames) as u64 * frame_ms.max(1)
}

/// Whether a one-shot action that started at `started` and ends at `until`
/// (render-clock seconds) has finished at `now`. The clip boundary is judged
/// in whole milliseconds, the unit `action_phase_ms` reports, so float error
/// in `started + duration` cannot keep a finished 800 ms swing on screen for
/// one more frame at phase 800. An endless action (sit, expression) never
/// expires here.
pub(crate) fn action_finished(now: f64, started: f64, until: f64) -> bool {
    if until.is_infinite() {
        return false;
    }
    let elapsed_ms = ((now - started) * 1_000.0).round();
    let duration_ms = ((until - started) * 1_000.0).round();
    elapsed_ms >= duration_ms
}

/// One step of a small LCG standing in for `GmRandom`.
pub(crate) fn next_roll(state: u32) -> u32 {
    state.wrapping_mul(1_103_515_245).wrapping_add(12_345)
}
