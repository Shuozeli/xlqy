//! The displayed clip and frame of one remote actor, and the basic-attack
//! outcomes that start its one-shot clips.

use bevy::platform::collections::HashSet;

use super::clips::{attack_clip, OneShotClips};
use super::projection::{select, MAGIC_ACTION};
use crate::game_render::actors::pose_clock;
use crate::ui::Entity;

const ACCEPTED: u8 = 1;
const HIT: u8 = 3;
const MISS: u8 = 4;
const KILLED: u8 = 5;

/// Route one basic-attack outcome: a peer's Accepted swing replays its
/// 攻01/攻02 once; a monster's hit aligns its 攻击 clip.
pub(crate) fn apply_outcome(
    clips: &mut OneShotClips,
    local_actor_id: &str,
    outcome: &xlqy_wire::ActionOutcome,
    now_ms: u64,
) {
    if outcome.kind != 1 || outcome.actor_id == local_actor_id {
        return;
    }
    let peer = outcome.actor_id.starts_with("entity/player/");
    match (peer, outcome.result) {
        (true, ACCEPTED) => {
            if let Some(action) = attack_clip(&outcome.ability).filter(|action| *action != "攻击")
            {
                clips.start(&outcome.actor_id, action, now_ms);
            }
        }
        (false, HIT | MISS | KILLED) => clips.hit(&outcome.actor_id, now_ms),
        _ => {}
    }
}

/// Drain the transport's basic-attack outcomes and forget invisible actors.
pub(crate) fn apply_outcomes(
    clips: &mut OneShotClips,
    local_actor_id: &str,
    entities: &[Entity],
    now_ms: u64,
) {
    let outcomes =
        std::mem::take(&mut *crate::runtime::inbox::COMBAT_OUTCOME_INBOX.lock().unwrap());
    for outcome in &outcomes {
        apply_outcome(clips, local_actor_id, outcome, now_ms);
    }
    let remote_casts =
        std::mem::take(&mut *crate::runtime::inbox::REMOTE_CAST_ACTION_INBOX.lock().unwrap());
    for cast in remote_casts {
        if cast.actor_id != local_actor_id {
            clips.start_cast(&cast.actor_id, &cast.cast_id, cast.action, now_ms);
        }
    }
    let visible: HashSet<&str> = entities.iter().map(|entity| entity.id.as_str()).collect();
    clips.retain_visible(&visible);
}

/// The source clip and the frame override for one remote actor.
pub(crate) fn pose(
    entity: &Entity,
    state_phase_ms: u64,
    clips: &mut OneShotClips,
    now_ms: u64,
) -> (Option<&'static str>, Option<usize>) {
    let selected = select(entity);
    if selected == Some("死亡") {
        clips.forget(&entity.id);
        let frame = crate::game_render::source_actor_action_frame_held(
            entity.sprite.as_ref(),
            "死亡",
            state_phase_ms,
        );
        return (selected, frame);
    }
    if entity.on_sale || matches!(entity.state, 2 | 5 | 6) {
        clips.forget(&entity.id);
    } else if let Some(descriptor) = entity.sprite.as_ref() {
        if selected == Some("攻击") {
            clips.enter_attack_state(&entity.id, now_ms.saturating_sub(state_phase_ms));
        }
        if let Some((action, frame)) = clips.frame(&entity.id, descriptor, now_ms) {
            return (Some(action), Some(frame));
        }
    }
    // A finished NPC_ATTACK returns to NPC_STAND (KmNpc::OnAttack).
    let selected = selected.filter(|action| *action != "攻击");
    // Source OnStand/OnRun loop from the state's entry frame; remote 法术 starts
    // at frame 0 from `state_phase_ms` and holds instead of looping from a random clock offset.
    let pose = selected.unwrap_or("站立");
    let frame = if pose == MAGIC_ACTION {
        crate::game_render::source_actor_action_frame_held(
            entity.sprite.as_ref(),
            MAGIC_ACTION,
            state_phase_ms,
        )
    } else {
        entity
            .sprite
            .as_ref()
            .filter(|_| pose_clock::is_looping_locomotion(pose))
            .map(|descriptor| {
                let (frames, frame_ms) = pose_clock::clip_timing(descriptor, pose);
                pose_clock::loop_frame(state_phase_ms, frames, frame_ms)
            })
    };
    (selected, frame)
}
