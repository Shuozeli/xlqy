//! One press, then the cast: a skill pressed while the hero runs or rides
//! waits here until the Run has stood at its next path point and the mount
//! is off (`KmSpc::UseSkill` casts only from NPC_STAND, and the server
//! refuses a mounted cast), then it is sent. Owner decision 2026-11-29 for
//! touch clients; the desktop keeps the source two-press rule.

use crate::Walker;

/// A queued cast older than this is dropped (the stop or dismount never
/// completed, e.g. a rejected checkpoint or a refused dismount).
pub const INTENT_TIMEOUT_MS: u64 = 3_000;

/// A press waiting for the hero to stand (and dismount) before it casts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CastIntent {
    pub skill_id: String,
    /// The target chosen at the press (re-resolved when it fires).
    pub target_id: Option<String>,
    pub created_ms: u64,
    pub dismount_sent: bool,
}

impl CastIntent {
    pub fn new(skill_id: &str, target_id: Option<String>, now_ms: u64) -> Self {
        Self {
            skill_id: skill_id.to_owned(),
            target_id,
            created_ms: now_ms,
            dismount_sent: false,
        }
    }
}

/// What the client does with a queued cast this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentStep {
    /// Still running (or waiting for the dismount to be acknowledged).
    Wait,
    /// Send the dismount now (once), then keep waiting.
    Dismount,
    /// Standing and on foot: send the cast.
    Fire,
    /// Timed out: drop it.
    Expired,
}

/// Advance `intent` against the walker and the server's mount state.
pub fn next_step(
    intent: &mut CastIntent,
    walker: &Walker,
    mounted: bool,
    now_ms: u64,
) -> IntentStep {
    if now_ms.saturating_sub(intent.created_ms) >= INTENT_TIMEOUT_MS {
        return IntentStep::Expired;
    }
    // KmGame::UseQuickSkill casts only from NPC_STAND: the stop at the next
    // path point (or a pending route) comes first, the dismount after.
    if walker.is_running() {
        return IntentStep::Wait;
    }
    if mounted {
        if intent.dismount_sent {
            return IntentStep::Wait;
        }
        intent.dismount_sent = true;
        return IntentStep::Dismount;
    }
    IntentStep::Fire
}
