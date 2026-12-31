//! The own blow, shown before the server answers.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use glam::Vec2;
use xlqy_core::{SkillPresentation, SkillPresentationKind};

use crate::{ui, world_overlays::clip_timing, Walker};

const ATTACK_TIMER_MS: u64 = 15 * 40;
static SWING_ROLL: AtomicU32 = AtomicU32::new(0x5eed);
static HURT_EFFECT_SEQ: AtomicU64 = AtomicU64::new(0);
static SWING_ENDED_MS: AtomicU64 = AtomicU64::new(0);

fn next_swing_roll() -> u32 {
    let prev = SWING_ROLL.load(Ordering::Relaxed);
    let next = prev.wrapping_mul(1_103_515_245).wrapping_add(12_345);
    SWING_ROLL.store(next, Ordering::Relaxed);
    next >> 16
}

fn is_swing_action(action: &str) -> bool {
    crate::runtime::inbox::is_swing_clip(action)
}

fn action_finished(now_sec: f64, started_sec: f64, until_sec: f64) -> bool {
    if until_sec.is_infinite() {
        return false;
    }
    let elapsed_ms = ((now_sec - started_sec) * 1_000.0).round();
    let duration_ms = ((until_sec - started_sec) * 1_000.0).round();
    elapsed_ms >= duration_ms
}

/// Start a predicted local basic-attack swing (`KmNpc::DoAttack`) when a
/// routed `"attack"` command is dispatched while within melee range.
pub fn predict_local_attack(
    walker: &Walker,
    world: &ui::WorldSnapshot,
    action: &str,
    argument: &str,
    now_sec: f64,
) {
    if action != "attack" {
        return;
    }
    let idle = walker.act.is_empty() && !walker.moving && walker.jump.is_none();
    let now_ms = (now_sec.max(0.0) * 1_000.0) as u64;
    let cooled_down = now_ms >= SWING_ENDED_MS.load(Ordering::Relaxed) + ATTACK_TIMER_MS;
    if !idle || world.char.mount || world.char.dead || !cooled_down {
        return;
    }
    let Some(target) = world
        .entities
        .iter()
        .find(|e| e.id == argument && e.hp > 0 && e.state != 8)
    else {
        return;
    };
    let hero = if walker.have_pos {
        walker.pos
    } else {
        Vec2::new(world.char.x as f32, world.char.y as f32)
    };
    if !xlqy_core::navigation::pending_action_in_range(
        "attack",
        (hero.x, hero.y),
        (target.x as f32, target.y as f32),
    ) {
        return;
    }
    let clip = if next_swing_roll() % 2 == 0 {
        "攻01"
    } else {
        "攻02"
    };
    let delta = Vec2::new(target.x as f32, target.y as f32) - hero;
    let dir = xlqy_core::source_direction_from_vector(delta.x, delta.y);
    crate::runtime::inbox::start_predicted_swing(
        &mut crate::runtime::inbox::LOCAL_SWING.lock().unwrap(),
        argument,
    );
    *crate::PENDING_ANIM.lock().unwrap() = Some(crate::PendingActorAction {
        action: clip.to_owned(),
        direction: Some(dir),
    });
}

pub fn end_swing_for_cast(walker: &mut Walker) {
    if !is_swing_action(&walker.act) {
        return;
    }
    *crate::runtime::inbox::LOCAL_SWING.lock().unwrap() = None;
    walker.act.clear();
    walker.act_until = 0.0;
}

/// Consume `PENDING_ANIM`, emit `效果/受伤/001..002` at `m_DirFrm - 3`, expire
/// finished one-shot swings so the hero returns to `"站立"`, and clear poses
/// when locomotion starts.
pub fn advance_local_swing(walker: &mut Walker, now_sec: f64) {
    if let Some(pending) = crate::PENDING_ANIM.lock().unwrap().take() {
        let act = pending.action;
        if let Some(dir) = pending.direction {
            walker.facing = crate::movement_sync::source_direction_vector(dir);
        }
        if act.is_empty() {
            walker.act.clear();
            walker.act_until = 0.0;
            return;
        }
        walker.act_started_at = now_sec;
        let duration = if is_swing_action(&act) {
            let world_guard = crate::FBS_WORLD.lock().unwrap();
            world_guard
                .as_ref()
                .and_then(|w| w.char.sprite.as_ref())
                .map(|sp| {
                    let (frames, frame_ms) = clip_timing(sp, &act);
                    (frames as u64 * frame_ms) as f64 / 1_000.0
                })
                .unwrap_or(0.8)
        } else if act == "打坐" || xlqy_core::appearance_action_id(&act).is_some() {
            f64::INFINITY
        } else {
            0.8
        };
        walker.act_until = walker.act_started_at + duration;
        walker.act = act;
    }
    show_local_swing_hit(walker, now_sec);
    if !walker.act.is_empty() && action_finished(now_sec, walker.act_started_at, walker.act_until) {
        if is_swing_action(&walker.act) {
            *crate::runtime::inbox::LOCAL_SWING.lock().unwrap() = None;
            SWING_ENDED_MS.store((now_sec.max(0.0) * 1_000.0) as u64, Ordering::Relaxed);
        }
        walker.act.clear();
    }
    xlqy_movement::reconcile_run_pose(walker);
}

fn show_local_swing_hit(walker: &Walker, now_sec: f64) {
    if !is_swing_action(&walker.act) {
        return;
    }
    let Some(swing) = crate::runtime::inbox::LOCAL_SWING.lock().unwrap().clone() else {
        return;
    };
    if swing.hit_shown {
        return;
    }
    // Preserve FBS_WORLD -> LOCAL_SWING lock order (matching `inbound.rs`).
    let presentation = {
        let world_guard = crate::FBS_WORLD.lock().unwrap();
        let (frames, frame_ms) = world_guard
            .as_ref()
            .and_then(|w| w.char.sprite.as_ref())
            .map(|sp| clip_timing(sp, &walker.act))
            .unwrap_or((10, 80));
        let elapsed_ms = ((now_sec - walker.act_started_at).max(0.0) * 1_000.0) as u64;
        if elapsed_ms < frames.saturating_sub(3) as u64 * frame_ms.max(1) {
            return;
        }
        if let Some(cur) = crate::runtime::inbox::LOCAL_SWING.lock().unwrap().as_mut() {
            cur.hit_shown = true;
        }
        let Some(world) = world_guard.as_ref() else {
            return;
        };
        world
            .entities
            .iter()
            .find(|e| e.id == swing.target_id && matches!(e.kind.as_str(), "enemy" | "corpse"))
            .map(|target| {
                let seq = HURT_EFFECT_SEQ.fetch_add(1, Ordering::Relaxed);
                let roll = next_swing_roll();
                let x = u16::try_from(target.x.max(0)).unwrap_or(u16::MAX);
                let y = u16::try_from(target.y.max(0)).unwrap_or(u16::MAX);
                let cast_id = format!("hurt/{}/{seq}", target.id);
                SkillPresentation {
                    kind: SkillPresentationKind::ActorEffect,
                    cast_id: cast_id.clone(),
                    geometry_seed: cast_id,
                    actor_id: target.id.clone(),
                    target_id: String::new(),
                    skill_id: xlqy_core::tr!("效果/受伤/{:03}", 1 + roll % 2),
                    level: 1,
                    actor_x: x,
                    actor_y: y,
                    target_x: x,
                    target_y: y,
                    direction: u8::try_from(target.direction.rem_euclid(8)).unwrap_or(0),
                    geometry_phase: 0,
                    retire_x: 0,
                    retire_y: 0,
                    explode: false,
                    map_id: world.char.map.clone(),
                    timer_carry: 0,
                    duration_ms: 0,
                }
            })
    };
    if let Some(ev) = presentation {
        crate::SKILL_PRESENTATION_INBOX.lock().unwrap().push(ev);
    }
}
