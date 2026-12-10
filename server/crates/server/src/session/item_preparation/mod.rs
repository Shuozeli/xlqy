//! Presentation of the source delayed item use (`准备使用`).
//!
//! `KmEquip::UseItem` (GameClient Equip.cpp:653-666) starts a 符 with
//! `m_Delay = 100` activations (4 s), `SetSpeed(4, m_DispName)` on the
//! 准备时间 bar, and `SendEffect("\\Skill\\效果\\聚气\\%03d.txt",
//! GmRandom(1, 3)), m_Delay)` that every nearby client attaches for the same
//! life. `KmNpc::DoRun` (blade2 KmNpc.cpp:276-289) deletes that 聚气效果
//! and zeroes `m_Delay`; the server's `RecvSpcRun/Stand/Jump/Attack/Magic/Sit`
//! zero `m_ItemTimer` (GameServer GameMain.cpp:1765-1998).
//!
//! The authoritative web server owns the timer, so this watch derives the
//! typed effect start and cancellation from `PlayerState::pending_item_use`
//! transitions instead of trusting a client-authored effect packet.
//!
//! Lifecycle divergence: neither `KmNpc::DoDie` (blade2 KmNpc.cpp:533-549)
//! nor the server death/relive/map paths zero `m_Delay`/`m_ItemTimer`, so the
//! Windows `SpcTimer` (GameMain.cpp:12131-12138) could still run the item
//! after death. The web server retires the timer on death, map change and
//! disconnect instead, and always reports that as a typed `Cancelled`
//! presentation on the map where the 聚气 effect was attached.

use xlqy3_shared::models::{PlayerState, S2cMsg, SkillPresentationKind};

/// `m_Delay = 100` source activations of 40 ms (Equip.cpp:662).
pub(in crate::session) const SOURCE_ITEM_PREPARATION_MS: u32 = 4_000;

/// Stable prefix shared with the client preparation bar.
pub(in crate::session) const ITEM_PREPARATION_CAST_PREFIX: &str = "item-prepare/";

#[derive(Debug, Clone, PartialEq, Eq)]
struct ObservedPreparation {
    cast_id: String,
    skill_id: String,
    ticks_remaining: u8,
    map_id: String,
    x: u16,
    y: u16,
}

/// Connection-local observer of the delayed item timer.
#[derive(Debug, Default)]
pub(in crate::session) struct ItemPreparationWatch {
    observed: Option<ObservedPreparation>,
    sequence: u64,
}

impl ItemPreparationWatch {
    /// Drop a timer the player can no longer complete: the player is dead, or
    /// the session left the map where the preparation started. Returns true
    /// when it cleared the timer, so the caller also clears the world mirror.
    pub(in crate::session) fn interrupt_orphaned(&self, player: &mut PlayerState) -> bool {
        if player.pending.pending_item_use.is_none() {
            return false;
        }
        let relocated = self
            .observed
            .as_ref()
            .is_some_and(|observed| observed.map_id != player.location.map);
        if !(player.actor.dead || relocated) {
            return false;
        }
        player.pending.pending_item_use = None;
        true
    }

    /// A closing connection can never finish the timer: cancel its effect.
    pub(in crate::session) fn retire_on_disconnect(
        &mut self,
        player: &mut PlayerState,
    ) -> Option<S2cMsg> {
        player.pending.pending_item_use = None;
        self.observe(player, false, 1)
    }

    /// Compare the current timer with the previous observation.
    ///
    /// `effect_tick_ran` is true only when the step since the previous
    /// observation was the one-second source timer: a 1 -> cleared transition
    /// there is `SpcUseItem` completion, which leaves the 100-activation
    /// effect to expire on its own. Every other clear is an interruption.
    /// `effect_variant` is the source `GmRandom(1, 3)` choice.
    pub(in crate::session) fn observe(
        &mut self,
        player: &PlayerState,
        effect_tick_ran: bool,
        effect_variant: u8,
    ) -> Option<S2cMsg> {
        match (
            self.observed.take(),
            player.pending.pending_item_use.as_ref(),
        ) {
            (None, None) => None,
            (Some(mut observed), Some(pending)) => {
                observed.ticks_remaining = pending.ticks_remaining;
                self.observed = Some(observed);
                None
            }
            (None, Some(pending)) => {
                self.sequence = self.sequence.wrapping_add(1);
                let observed = ObservedPreparation {
                    cast_id: format!(
                        "{ITEM_PREPARATION_CAST_PREFIX}{}/{}",
                        player.name, self.sequence
                    ),
                    skill_id: xlqy3_shared::tr!("效果/聚气/{:03}", effect_variant.clamp(1, 3)),
                    ticks_remaining: pending.ticks_remaining,
                    map_id: player.location.map.clone(),
                    x: player.location.x,
                    y: player.location.y,
                };
                let message = presentation(
                    player,
                    &observed,
                    SkillPresentationKind::ActorEffect,
                    SOURCE_ITEM_PREPARATION_MS,
                );
                self.observed = Some(observed);
                Some(message)
            }
            (Some(observed), None) => {
                // A death in the same tick (poison, burn) is never completion.
                let completed =
                    effect_tick_ran && observed.ticks_remaining <= 1 && !player.actor.dead;
                (!completed)
                    .then(|| presentation(player, &observed, SkillPresentationKind::Cancelled, 0))
            }
        }
    }
}

fn presentation(
    player: &PlayerState,
    observed: &ObservedPreparation,
    kind: SkillPresentationKind,
    duration_ms: u32,
) -> S2cMsg {
    S2cMsg::SkillPresentation {
        kind,
        cast_id: observed.cast_id.clone(),
        geometry_seed: observed.cast_id.clone(),
        actor_id: crate::world::player_entity_id(&player.name),
        target_id: String::new(),
        skill_id: observed.skill_id.clone(),
        level: 1,
        actor_x: observed.x,
        actor_y: observed.y,
        target_x: observed.x,
        target_y: observed.y,
        direction: player.location.move_direction,
        geometry_phase: 0,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: observed.map_id.clone(),
        timer_carry: 0,
        duration_ms,
    }
}

/// Advance the one-second `m_ItemTimer`; true when it reaches zero.
///
/// A dead player never completes the item: the same tick may have applied a
/// lethal effect before this timer runs.
pub(in crate::session) fn advance_timer(player: &mut PlayerState) -> bool {
    if player.actor.dead {
        player.pending.pending_item_use = None;
        return false;
    }
    let Some(pending) = player.pending.pending_item_use.as_mut() else {
        return false;
    };
    pending.ticks_remaining = pending.ticks_remaining.saturating_sub(1);
    pending.ticks_remaining == 0
}

/// Send the presentation to this client, broadcast it on the map that owns
/// the effect, and keep the world mirror's timer in step after a lifecycle
/// interruption.
pub(in crate::session) async fn publish(
    world: &crate::world::SharedWorld,
    player: &PlayerState,
    message: Option<S2cMsg>,
    interrupted: bool,
) {
    crate::session::world_job::on_world(world, |job_world| {
        publish_in(&mut *job_world, player, message, interrupted)
    })
    .await
}

/// [`publish`] on the world itself (inside a world job).
pub(in crate::session) fn publish_in(
    world: &mut crate::world::World,
    player: &PlayerState,
    message: Option<S2cMsg>,
    interrupted: bool,
) {
    if interrupted {
        if let Some(online) = world.online.get_mut(&player.name) {
            online.pending.pending_item_use = None;
        }
    }
    let Some(message) = message else {
        return;
    };
    let S2cMsg::SkillPresentation { map_id, .. } = &message else {
        return;
    };
    if let Some(map) = world.maps.get(map_id) {
        map.broadcast(message);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod lifecycle_tests;
