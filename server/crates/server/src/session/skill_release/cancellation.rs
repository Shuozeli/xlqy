//! Tells the clients that a skill preparation was broken off.
//!
//! In the source every client runs `KmNpc::DoRun` (blade2 KmNpc.cpp:276-289)
//! itself, which ends the 准备时间 bar and the 法术 pose. Our client holds
//! the pose until the server names the end of the cast: without this message
//! a hero who walked off during a long preparation stayed "casting" for the
//! client, and every later skill press was ignored (reported 2026-12-27).
//!
//! Many places clear `PlayerState::pending_skill_cast` (run, stand, death,
//! map change, a missing item at release), so this watch derives the message
//! from the transition instead of asking each of them to send it.

use xlqy3_shared::models::{PendingSkillCast, PlayerState, S2cMsg, SkillPresentationKind};

/// Connection-local observer of the skill preparation.
#[derive(Debug, Default)]
pub(in crate::session) struct SkillCastWatch {
    observed: Option<PendingSkillCast>,
}

impl SkillCastWatch {
    /// Compare the current preparation with the previous observation; the
    /// `Cancelled` presentation of one that ended without its release.
    pub(in crate::session) fn observe(&mut self, player: &PlayerState) -> Option<S2cMsg> {
        let pending = player.pending_skill_cast.as_ref();
        let same = |cast: &PendingSkillCast| {
            pending.is_some_and(|pending| pending.geometry_seed == cast.geometry_seed)
        };
        if self.observed.as_ref().is_some_and(same) {
            return None;
        }
        let ended = std::mem::replace(&mut self.observed, pending.cloned())?;
        (!released(player, &ended)).then(|| cancelled(player, &ended))
    }
}

/// A release starts the actor's tail; its magic may outlive that tail.
fn released(player: &PlayerState, cast: &PendingSkillCast) -> bool {
    player.skill_release_tail.is_some()
        || player
            .pending_skill_impacts
            .iter()
            .any(|impact| impact.geometry_seed == cast.geometry_seed)
}

fn cancelled(player: &PlayerState, cast: &PendingSkillCast) -> S2cMsg {
    let mut message = crate::session::preparing_skill_presentation(player, cast, 0);
    if let S2cMsg::SkillPresentation { kind, .. } = &mut message {
        *kind = SkillPresentationKind::Cancelled;
    }
    message
}
