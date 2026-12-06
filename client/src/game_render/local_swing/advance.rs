//! Apply pending local actions to the walker each frame, start a swing on
//! click and show its hit effect.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use bevy::prelude::Vec2;

use super::{effect, model};
use crate::movement_sync::Walker;
use crate::runtime::inbox::{self, PendingActorAction};

static ROLL: AtomicU32 = AtomicU32::new(0x5eed);
static EFFECT_SEQUENCE: AtomicU64 = AtomicU64::new(0);
/// Render-clock millisecond at which the last swing ended (`m_AttackTimer`).
static SWING_ENDED_MS: AtomicU64 = AtomicU64::new(0);

fn roll() -> u32 {
    let next = model::next_roll(ROLL.load(Ordering::Relaxed));
    ROLL.store(next, Ordering::Relaxed);
    next >> 16
}

fn is_swing(action: &str) -> bool {
    inbox::is_swing_clip(action)
}

fn clip_timing(world: Option<&crate::ui::WorldSnapshot>, action: &str) -> Option<(usize, u64)> {
    world?
        .char
        .sprite
        .as_ref()?
        .actions
        .iter()
        .find(|entry| entry.name == action)
        .map(|entry| (entry.frames.max(1) as usize, entry.frame_ms.max(40) as u64))
}

/// A routed action reached the transport: a basic attack swings locally
/// (`DoAttack`). Skills enter 法术 through `route_quick_skill` (`DoMagic`).
pub(crate) fn predict_routed(
    walker: &Walker,
    world: &crate::ui::WorldSnapshot,
    action: &str,
    argument: &str,
    now_seconds: f64,
) {
    if action == "attack" {
        predict(walker, world, argument, now_seconds);
    }
}

/// `ChangeState(NPC_MAGIC)` replaces a running attack pose: once the local
/// hero's 法术 starts, the interrupted swing must not resume afterwards.
pub(crate) fn end_swing_for_cast(walker: &mut Walker) {
    if !is_swing(&walker.act) {
        return;
    }
    *inbox::LOCAL_SWING.lock().unwrap() = None;
    walker.act.clear();
    walker.act_until = 0.0;
}

/// Start the swing locally when the routed basic attack was sent and the
/// original client would have swung (`KmNpc::DoAttack`).
fn predict(walker: &Walker, world: &crate::ui::WorldSnapshot, target_id: &str, now_seconds: f64) {
    let now_ms = (now_seconds.max(0.0) * 1_000.0) as u64;
    let request = model::SwingRequest {
        idle: walker.act.is_empty() && !walker.moving && walker.jump.is_none(),
        mounted: world.char.mount,
        dead: world.char.dead,
        cooled_down: now_ms >= SWING_ENDED_MS.load(Ordering::Relaxed) + model::ATTACK_TIMER_MS,
        actor: walker.pos,
        target: world
            .entities
            .iter()
            .find(|entity| entity.id == target_id && entity.hp > 0 && entity.state != 8)
            .map(|entity| Vec2::new(entity.x as f32, entity.y as f32)),
        roll: roll(),
    };
    let Some((action, direction)) = model::plan(request) else {
        return;
    };
    inbox::start_predicted_swing(&mut inbox::LOCAL_SWING.lock().unwrap(), target_id);
    *inbox::PENDING_ANIM.lock().unwrap() = Some(PendingActorAction {
        action: action.into(),
        direction: Some(direction),
    });
}

/// Consume the pending one-shot action and expire the running one.
pub(crate) fn advance(walker: &mut Walker, now_seconds: f64) {
    if let Some(pending) = inbox::PENDING_ANIM.lock().unwrap().take() {
        let action = pending.action;
        if let Some(direction) = pending.direction {
            walker.facing = crate::movement_sync::source_direction_vector(direction);
        }
        if action.is_empty() {
            walker.act.clear();
            walker.act_until = 0.0;
            return;
        }
        walker.act_started_at = now_seconds;
        let duration = if is_swing(&action) {
            let world = inbox::FBS_WORLD.lock().unwrap();
            clip_timing(world.as_ref(), &action)
                .map(|(frames, frame_ms)| (frames as u64 * frame_ms) as f64 / 1_000.0)
                .unwrap_or(0.8)
        } else if action == "打坐" || xlqy_core::appearance_action_id(&action).is_some() {
            // Source SitDown and ActionMenu expressions persist until a later
            // stand/run transition; neither expires after one animation cycle.
            f64::INFINITY
        } else {
            0.8
        };
        walker.act_until = walker.act_started_at + duration;
        walker.act = action;
    }
    show_hit(walker, now_seconds);
    if model::action_finished(now_seconds, walker.act_started_at, walker.act_until) {
        if is_swing(&walker.act) {
            *inbox::LOCAL_SWING.lock().unwrap() = None;
            SWING_ENDED_MS.store((now_seconds.max(0.0) * 1_000.0) as u64, Ordering::Relaxed);
        }
        walker.act.clear();
    }
    crate::movement_sync::reconcile_run_pose(walker);
}

/// At the swing's hit frame, add 受伤 to a monster victim once.
fn show_hit(walker: &Walker, now_seconds: f64) {
    if !is_swing(&walker.act) {
        return;
    }
    let Some(swing) = inbox::LOCAL_SWING.lock().unwrap().clone() else {
        return;
    };
    if swing.hit_shown {
        return;
    }
    // FBS_WORLD before LOCAL_SWING, the order the inbound handlers use.
    let presentation = {
        let world_guard = inbox::FBS_WORLD.lock().unwrap();
        let (frames, frame_ms) = clip_timing(world_guard.as_ref(), &walker.act).unwrap_or((10, 80));
        let elapsed_ms = ((now_seconds - walker.act_started_at).max(0.0) * 1_000.0) as u64;
        if !model::hit_due(frames, frame_ms, elapsed_ms) {
            return;
        }
        if let Some(current) = inbox::LOCAL_SWING.lock().unwrap().as_mut() {
            current.hit_shown = true;
        }
        let Some(world) = world_guard.as_ref() else {
            return;
        };
        world
            .entities
            .iter()
            .find(|entity| entity.id == swing.target_id && effect::receives_hurt_effect(entity))
            .map(|target| {
                let sequence = EFFECT_SEQUENCE.fetch_add(1, Ordering::Relaxed);
                effect::hurt_effect(target, &world.char.map, roll(), sequence)
            })
    };
    if let Some(presentation) = presentation {
        inbox::SKILL_PRESENTATION_INBOX
            .lock()
            .unwrap()
            .push(presentation);
    }
}
