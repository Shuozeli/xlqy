//! Server answers to the hero's actions: every refusal becomes a typed
//! notice, a cast's answer settles the cast in flight, and a refused
//! basic-attack repeat runs at the target again (source AI `DoRun`).

use xlqy_movement::{Outbox, RefusedAction, BASIC_ATTACK_KIND, REJECTED_RESULT};
use xlqy_wire::ActionOutcome;

use super::world::run_context;
use super::{MotionOwner, NoticeKind};
use crate::WebClient;

/// `ActionOutcome.kind` values (common.fbs `ActionKind`).
const SKILL_KIND: u8 = 2;
const INTERACT_KIND: u8 = 3;
const PICKUP_KIND: u8 = 4;

/// The notice kind of a refusal `reason` for an action of `kind`.
pub(crate) fn notice_kind(kind: u8, reason: &str) -> NoticeKind {
    match reason {
        "mounted" | "invalid-state" | "dead" | "transformed" | "faint" | "assistant-running" => {
            return NoticeKind::State;
        }
        "out-of-range" | "no-path" | "blocked" => {
            if kind != SKILL_KIND {
                return NoticeKind::Path;
            }
        }
        _ => {}
    }
    match kind {
        BASIC_ATTACK_KIND => NoticeKind::Attack,
        SKILL_KIND => NoticeKind::Cast,
        INTERACT_KIND | PICKUP_KIND => NoticeKind::Item,
        _ => NoticeKind::Other,
    }
}

impl WebClient {
    /// One `S2cActionResult` before the world store applies it.
    pub(crate) fn hero_action_outcome(&mut self, outcome: &ActionOutcome) {
        let Some(world) = self.store.world() else {
            return;
        };
        if outcome.actor_id != format!("entity/player/{}", world.char.name) {
            return;
        }
        if outcome.client_action_id != 0 {
            self.game.hero.clock.settle(outcome.client_action_id);
        }
        if outcome.result != REJECTED_RESULT {
            return;
        }
        let text = xlqy_core::action_feedback::rejection_message(&outcome.reason);
        let kind = notice_kind(outcome.kind, &outcome.reason);
        self.game.hero.notice(kind, &outcome.reason, text);
        self.revision = self.revision.wrapping_add(1);
        if self.game.hero.owner != MotionOwner::Hero {
            return;
        }
        let refused = RefusedAction {
            kind: outcome.kind,
            result: outcome.result,
            reason: &outcome.reason,
            actor_id: &outcome.actor_id,
            target_id: &outcome.target_id,
        };
        let chase = xlqy_movement::refused_repeat_target(
            refused,
            &self.game.hero.walker,
            world,
            |_, entity| xlqy_movement::is_hostile(entity),
        );
        let Some((target_id, target)) = chase else {
            return;
        };
        let context = run_context(Some(world));
        let mut out = Outbox::new();
        xlqy_movement::interact_or_request_approach(
            &mut self.game.hero.walker,
            "attack",
            &target_id,
            target,
            context,
            &mut out,
        );
        self.send_motion(out);
    }
}
