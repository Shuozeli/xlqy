//! Direct native 2D world renderer (`WorldStage._draw()`) & world touch
//! hit-testing for the Godot 4 client, with 100% visual & behavioral parity
//! with the Web/Bevy (`game_render`) world renderer:
//! - `KmObj::DrawName` nameplates (`[金..土]`, `[可剥取]`, `名[主人]`, `[切磋]/[仇杀]`),
//!   Talk NPC yellow `(255,255,0)`, 5-tier `MonsterGrade` & PK/`AscensionClass` colors,
//!   and `KmMpc::DrawMenpai` cyan `(0,219,255)` guild labels (`帮派名[称号]`).
//! - Exact per-sprite `overlay_frame_top` head anchors, sub-pixel centered text,
//!   and 4-neighbor `(-1,0),(1,0),(0,-1),(0,1)` black pixel outlines (`KmDotFont::DrawFontOutLine`).
//! - Exact `remote_pose` + `OneShotClips` + `PoseClock` + `CorpseFadeTracker` (`尸体=0`)
//!   + `entity_stealth_alpha` + local predicted swings & `效果/受伤` hit splatters.
//! - Exact `KmMapDraw::InsertObj` (`KmQuad::Compare`) isometric painter order
//!   with owner-layered `KmEffect`s (`SkillVisualStateMachine`).
//! - Authentic `KmHurtEffect` bitmap hurt/EXP digits, animated 10-frame NPC task
//!   marks, 15-frame player `cloth_effect` glow auras, `vending-sign_f000.png`
//!   stall banners, and 10s `OverheadChatState` speech bubbles.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use glam::Vec2;
use godot::builtin::{Color, Rect2, Vector2};
use godot::classes::{Font, ImageTexture, Node2D, Texture2D};
use godot::obj::Gd;
use serde_json::Value;
use xlqy_core::npc_task_marks::{NpcTaskMarkKind, MARK_ABOVE_FRAME_TOP, MARK_FRAMES};
use xlqy_core::{
    select_frame, EntityInteraction, FrameSelection, Playback, RemoteMotionPoint,
    SkillPresentation, SkillPresentationKind, SkillVfxMachine, SkillVisualPoint, StatusEffectKind,
};

use crate::package_assets::frames::{parse_equipment_appearance, player};
use crate::map_view::{self, MapDrawStats, ViewGeometry};
use crate::tex_cache::GodotTextureCache;
use crate::world_overlays::{
    actor_name_visible, actor_overlay_visibility, all_hurt_digit_paths, attached_effect,
    bubble_world_y, cast_gather_effect, clip_timing, effect_quad, entity_label, glyph_path,
    guild_label, hurt_layout, hurt_motion, layer_effects_into_order, local_action, magnify, name_color,
    overlay_frame_top, plan_map_presentation, player_color, player_label, remote_pose, rgb8,
    scene_object_quad, skill_stage_geometry, skill_stage_name, skill_visual_declaration,
    source_actor_action_frame, source_actor_action_frame_held, source_life_color,
    source_painter_order, source_quad_at, source_stage_sound, stage_rows_with_direction,
    ActorStateClock, CorpseFadeTracker, CorpsePresentation, DrawableKind, EffectOwnerLayer,
    HurtOwner, HurtState, LocalPoseInput, MapPresentationPlan, OneShotClips, OrderedItem,
    OverheadChatState, PoseClock, PoseSource, SourceQuad, WorldDrawable, ABOVE_FRAME_TOP,
    DIGIT_SIZE, EXP_LABEL_SIZE,
};
use crate::world_click::Aim;
use crate::{ui, ActiveCastPreparation, Actions, CastPreparation, MapGrid, Walker};

include!(concat!(env!("OUT_DIR"), "/warrior_ultimate_skills.rs"));

pub(crate) const LOGICAL_WIDTH: f32 = 800.0;
pub(crate) const LOGICAL_HEIGHT: f32 = 600.0;
const MARGIN: f32 = 224.0;
const LOADING_GRID_CELL: f32 = 256.0;
const VENDING_SIGN_WIDTH: f32 = 119.0;
const VENDING_SIGN_HEIGHT: f32 = 19.0;
const BUBBLE_HEIGHT: f32 = 15.0;
const BUBBLE_PAD_X: f32 = 6.0;
const MOUNTED_Z: f32 = 60.0;
/// Smallest half-width, in screen pixels, of an actor's tap box (about 5 mm on
/// a 420 dpi 20:9 phone, whose canvas is 1280x576).
const MIN_ACTOR_TAP_PX: f32 = 44.0;
const ATTACK_TIMER_MS: u64 = 15 * 40;
const LEVEL_UP_TIP_SOUND: &str = "assets/ui/trade/invitation.wav";

static SWING_ROLL: AtomicU32 = AtomicU32::new(0x5eed);
static HURT_EFFECT_SEQ: AtomicU64 = AtomicU64::new(0);
static SWING_ENDED_MS: AtomicU64 = AtomicU64::new(0);

pub fn logical_scale(vp_w: f32, vp_h: f32) -> f32 {
    (vp_w / LOGICAL_WIDTH).min(vp_h / LOGICAL_HEIGHT).max(0.01)
}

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

#[derive(Default)]
pub struct WorldRenderState {
    pub vfx_declarations: Option<Value>,
    pub vfx_machine: SkillVfxMachine,
    pub played_vfx_sounds: HashSet<String>,
    pub pose_clock: PoseClock,
    pub state_clock: ActorStateClock,
    pub one_shot_clips: OneShotClips,
    pub corpse_fade: CorpseFadeTracker,
    pub hurt_state: HurtState,
    pub hurt_digits_warmed: bool,
    pub last_tick_sec: Option<f64>,
    pub overhead_chat: OverheadChatState,
    ground: map_view::GroundBlocks,
    pub text_lines: crate::text_lines::TextLines,
    pub text_metrics: HashMap<(String, i32), (f32, f32, f32)>,
    pub click_marker: Option<(Vec2, u64)>,
    pub screen_fade_alpha: f32,
    pub screen_fade: crate::screen_fade::ScreenFadeState,
    /// 过关特效 show (shared `xlqy_core::fireworks`), on the `now_sec` clock.
    pub fireworks: xlqy_core::fireworks::FireworksPlayer,
    /// Last actor frame loaded per visual key + body identity so cold walk/turn
    /// frames hold the previous pose smoothly without flickering blank.
    pub fallback_tex: HashMap<String, (String, Gd<ImageTexture>, u32, u32, f32, f32)>,
    /// The visible box of the 死亡 frame each corpse was last drawn with, as
    /// offsets from its feet in world pixels, by entity id (tap picking).
    pub corpse_boxes: HashMap<String, (Vec2, Vec2)>,
    pub map_tiles_loaded: bool,
    pub player_sprite_loaded: bool,
    pub visible_sprites_loaded: bool,
    /// Source per-object animation clocks (shared with the desktop client).
    pub(crate) object_clocks: crate::object_clock::ObjectClocks,
    /// Last loaded frame of each `(ground, index)` object, shown while the
    /// current frame is still decoding so animated objects never blink.
    pub object_displayed: HashMap<(bool, usize), String>,
    pub object_clock_sec: Option<f64>,
    pub map_stats: MapDrawStats,
    pub hero_motion: map_view::HeroMotionStats,
}

impl WorldRenderState {
    pub fn ensure_vfx_manifest(&mut self) {
        if self.vfx_declarations.is_none() {
            let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/ui_skills.json"));
            self.vfx_declarations = serde_json::from_slice(bytes).ok();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ingest_events(
        &mut self,
        world: &ui::WorldSnapshot,
        walker: &mut Walker,
        preparation: &mut CastPreparation,
        remote_positions: &[RemoteMotionPoint],
        remote_poses: &[(i64, u8, i64)],
        remote_lifts: &[i32],
        sound_on: bool,
        now_ms: u64,
        now_sec: f64,
    ) {
        self.ensure_vfx_manifest();
        let hero_pos = map_view::hero_draw_pos(walker, world);
        let hx_i = hero_pos.x.round() as i32;
        let hy_i = hero_pos.y.round() as i32;
        let local_actor_id = format!("entity/player/{}", world.char.name);
        let local_dir = xlqy_core::source_direction_from_vector(walker.facing.x, walker.facing.y);

        // 1. Map presentations & level-up attached effects
        let map_events: Vec<_> = crate::runtime::inbox::MAP_PRESENTATION_INBOX
            .lock()
            .unwrap()
            .drain(..)
            .collect();
        for mev in map_events {
            if let Some(plan) = plan_map_presentation(
                mev,
                &local_actor_id,
                &world.char.map,
                hero_pos.x.clamp(0.0, f32::from(u16::MAX)) as u16,
                hero_pos.y.clamp(0.0, f32::from(u16::MAX)) as u16,
                local_dir,
            ) {
                match plan {
                    MapPresentationPlan::AttachedEffect(eff) => {
                        crate::SKILL_PRESENTATION_INBOX.lock().unwrap().push(eff);
                    }
                    MapPresentationPlan::LevelUpTip(level) => {
                        crate::runtime::inbox::LEVEL_UP_TIP.lock().unwrap().show(level);
                        if sound_on {
                            let gain = crate::audio::source_magic_gain(0, 0);
                            crate::audio::enqueue_sfx(LEVEL_UP_TIP_SOUND, gain);
                        }
                    }
                }
            }
        }

        // 2. Remote basic-attack outcomes & warrior ultimate cast clips
        for outcome in crate::runtime::inbox::COMBAT_OUTCOME_INBOX
            .lock()
            .unwrap()
            .drain(..)
        {
            self.one_shot_clips
                .apply_outcome(&local_actor_id, &outcome, now_ms);
        }
        for rc in crate::runtime::inbox::REMOTE_CAST_ACTION_INBOX
            .lock()
            .unwrap()
            .drain(..)
        {
            self.one_shot_clips
                .start_cast(&rc.actor_id, &rc.cast_id, rc.action, now_ms);
        }

        // 3. Skill VFX state machine (`Preparing` / `Released` / `Retired` / `ActorEffect`)
        let skill_events: Vec<_> = crate::SKILL_PRESENTATION_INBOX
            .lock()
            .unwrap()
            .drain(..)
            .collect();
        for ev in skill_events {
            if !ev.map_id.is_empty() && ev.map_id != world.char.map {
                continue;
            }
            if ev.actor_id == local_actor_id {
                if matches!(
                    ev.kind,
                    SkillPresentationKind::Preparing | SkillPresentationKind::Released
                ) {
                    walker.facing = crate::movement_sync::source_direction_vector(ev.direction);
                    end_swing_for_cast(walker);
                }
                match ev.kind {
                    SkillPresentationKind::Preparing => {
                        let skill_name = world
                            .skill_defs
                            .iter()
                            .find(|s| s.skill_id == ev.skill_id)
                            .map(|s| s.name.clone())
                            .unwrap_or_else(|| ev.skill_id.clone());
                        let actor_action = warrior_ultimate_action(&ev.skill_id)
                            .unwrap_or("法术")
                            .to_owned();
                        preparation.active = Some(ActiveCastPreparation {
                            cast_id: ev.cast_id.clone(),
                            skill_id: ev.skill_id.clone(),
                            skill_name,
                            actor_action,
                            started_at_ms: now_ms,
                            duration_ms: ev.duration_ms.max(400),
                        });
                    }
                    SkillPresentationKind::Released => {
                        preparation.active = None;
                        if let Some(ult) = warrior_ultimate_action(&ev.skill_id) {
                            walker.act = ult.to_owned();
                            walker.act_started_at = now_sec;
                            walker.act_until = now_sec + 0.85;
                        }
                    }
                    SkillPresentationKind::Cancelled => {
                        if preparation
                            .active
                            .as_ref()
                            .is_some_and(|a| a.cast_id == ev.cast_id)
                        {
                            preparation.active = None;
                        }
                    }
                    _ => {}
                }
            } else if ev.actor_id.starts_with("entity/player/")
                && matches!(
                    ev.kind,
                    SkillPresentationKind::Preparing | SkillPresentationKind::Released
                )
            {
                if let Some(ult) = warrior_ultimate_action(&ev.skill_id) {
                    self.one_shot_clips
                        .start_cast(&ev.actor_id, &ev.cast_id, ult, now_ms);
                }
            }

            if let Some(manifest) = self.vfx_declarations.as_ref() {
                if let Some(gather) = cast_gather_effect(&ev) {
                    if let Some(g_decl) = skill_visual_declaration(manifest, &gather.skill_id) {
                        self.vfx_machine.apply_with_local_actor(
                            &gather,
                            &g_decl,
                            Some(&local_actor_id),
                            now_ms,
                        );
                    }
                }
                if let Some(decl) = skill_visual_declaration(manifest, &ev.skill_id) {
                    self.vfx_machine.apply_with_local_actor(
                        &ev,
                        &decl,
                        Some(&local_actor_id),
                        now_ms,
                    );
                    if let Some(att) = attached_effect(&ev, &decl) {
                        if let Some(a_decl) = skill_visual_declaration(manifest, &att.skill_id) {
                            self.vfx_machine.apply_with_local_actor(
                                &att,
                                &a_decl,
                                Some(&local_actor_id),
                                now_ms,
                            );
                        }
                    }
                }
            }
        }

        // 4. Reconcile persistent status-effect buff auras & advance VFX clock
        let local_mounted = world.char.mount
            || world
                .char
                .sprite
                .as_ref()
                .is_some_and(|s| s.frame_base.trim_start_matches('/').starts_with("mount/"));
        let local_lift = walker
            .jump
            .as_ref()
            .map_or(if local_mounted { 60 } else { 0 }, |j| j.flight.z());
        if let Some(manifest) = self.vfx_declarations.as_ref() {
            let status_decls: Vec<_> = world
                .status_effects
                .iter()
                .filter(|eff| {
                    matches!(
                        eff.kind,
                        StatusEffectKind::SelfSkill | StatusEffectKind::ReceivedSkill
                    )
                })
                .filter_map(|eff| skill_visual_declaration(manifest, &eff.effect_id))
                .collect();
            self.vfx_machine.reconcile_status_effects_with_lift(
                status_decls.iter(),
                &world.char.map,
                SkillVisualPoint {
                    x: hero_pos.x.clamp(0.0, f32::from(u16::MAX)) as u16,
                    y: hero_pos.y.clamp(0.0, f32::from(u16::MAX)) as u16,
                },
                local_lift,
                now_ms,
            );
        }
        self.vfx_machine.advance_to(now_ms);

        // Trigger stage SFX once per `(cast_id, stage)` when scheduled stage starts
        let mut live_sound_keys = HashSet::new();
        if let Some(manifest) = self.vfx_declarations.as_ref() {
            for visual in self.vfx_machine.active() {
                let stage_str = skill_stage_name(visual.stage);
                let key = format!("{}|{stage_str}", visual.cast_id);
                live_sound_keys.insert(key.clone());
                if visual.started_at_ms > now_ms || self.played_vfx_sounds.contains(&key) {
                    continue;
                }
                self.played_vfx_sounds.insert(key);
                if !sound_on {
                    continue;
                }
                if let Some(pres) = manifest
                    .get("presentations")
                    .and_then(|p| p.get(&visual.skill_id))
                {
                    let move_code = pres["move_code"]
                        .as_i64()
                        .and_then(|c| i32::try_from(c).ok())
                        .unwrap_or(-1);
                    let has_fly = pres["stages"]["fly"]["frames"]
                        .as_array()
                        .is_some_and(|f| !f.is_empty());
                    let cast_snd = pres["stages"]["cast"]["sound"].as_str();
                    let explode_snd = pres["stages"]["explode"]["sound"].as_str();
                    if let Some(snd) =
                        source_stage_sound(visual.stage, move_code, has_fly, cast_snd, explode_snd)
                    {
                        let gain = crate::audio::source_magic_gain(
                            i32::from(visual.origin.x) - hx_i,
                            i32::from(visual.origin.y) - hy_i,
                        );
                        crate::audio::enqueue_sfx(snd, gain);
                    }
                }
            }
        }
        self.played_vfx_sounds.retain(|k| live_sound_keys.contains(k));

        // 5. Screen fade & fireworks
        for fade in crate::SCREEN_FADE_INBOX.lock().unwrap().drain(..) {
            self.screen_fade.begin(fade, now_ms);
        }
        if let Some((interaction_id, fade_id)) = self.screen_fade.advance(now_ms) {
            crate::net::send_bytes(&xlqy_wire::encode_screen_fade_complete(
                &interaction_id,
                &fade_id,
            ));
        }
        self.screen_fade_alpha = self.screen_fade.alpha();
        self.fireworks
            .receive(crate::runtime::inbox::stage_clear::drain(), now_sec);

        // 6. Overhead 10s speech bubbles (`KmMpc::DrawChat`)
        self.overhead_chat.observe(&world.chat_log, now_sec);

        // 7. Prune absent actors & observe HP / EXP into `KmHurtEffect` bitmap floaters
        let visible_ids: HashSet<&str> = world.entities.iter().map(|e| e.id.as_str()).collect();
        self.one_shot_clips.retain_visible(&visible_ids);
        self.state_clock.retain(|id| visible_ids.contains(id));
        self.pose_clock
            .retain(|id| id == "player.local" || visible_ids.contains(id));
        self.corpse_fade.retain(|id| visible_ids.contains(id));
        self.corpse_boxes
            .retain(|id, _| visible_ids.contains(id.as_str()));
        self.fallback_tex
            .retain(|key, _| held_pose_stays(key, &visible_ids));

        let dt = self
            .last_tick_sec
            .replace(now_sec)
            .map_or(0.016, |prev| (now_sec - prev).clamp(0.0, 0.25) as f32);
        let npc_deaths = crate::runtime::inbox::take_npc_deaths();

        let local_mounted_sprite = world.char.mount && world.char.mount_sprite.is_some();
        let local_desc = if local_mounted_sprite {
            world.char.mount_sprite.as_ref()
        } else {
            world.char.sprite.as_ref()
        };
        let (local_act, _) = local_action(LocalPoseInput {
            dead: world.char.dead,
            on_sale: world.on_sale,
            mounted: local_mounted_sprite,
            moving: walker.moving,
            preparation_action: preparation.active.as_ref().map(|a| a.actor_action.as_str()),
            act: &walker.act,
        });
        let local_draw_pos = walker
            .jump
            .as_ref()
            .map_or(hero_pos, |j| Vec2::new(hero_pos.x, hero_pos.y - j.flight.z() as f32));
        let local_top = overlay_frame_top(
            local_draw_pos,
            local_desc,
            i64::from(local_dir),
            Some(local_act),
        );
        let local_anchor = Vec2::new(local_draw_pos.x, local_top - ABOVE_FRAME_TOP);
        self.hurt_state.observe_life(
            "player.local",
            world.char.life[0],
            HurtOwner::Local,
            local_anchor,
            None,
        );
        self.hurt_state.observe_exp(world.char.exp, local_anchor);

        for (idx, ent) in world.entities.iter().enumerate() {
            if !matches!(
                ent.kind.as_str(),
                "enemy" | "corpse" | "npc" | "player" | "pet" | "summon"
            ) {
                continue;
            }
            let (dir, _, st) = remote_poses
                .get(idx)
                .copied()
                .unwrap_or((ent.direction, ent.appearance_action, ent.state));
            let pos = remote_positions
                .get(idx)
                .map(|p| Vec2::new(p.x, p.y))
                .unwrap_or_else(|| Vec2::new(ent.x as f32, ent.y as f32));
            let top = overlay_frame_top(pos, ent.sprite.as_ref(), dir, None);
            let dead = st == 8 || ent.state == 8 || ent.kind == "corpse";
            let owner = if ent.kind == "enemy" || ent.kind == "corpse" {
                HurtOwner::Monster
            } else {
                HurtOwner::Actor
            };
            self.hurt_state.observe_life(
                &ent.id,
                if dead { 0 } else { ent.hp },
                owner,
                Vec2::new(pos.x, top - ABOVE_FRAME_TOP),
                npc_deaths.get(&ent.id).copied(),
            );
        }
        let _ = remote_lifts;
        self.hurt_state
            .retain_actors(|id| id == "player.local" || visible_ids.contains(id));
        self.hurt_state.advance(dt);
    }

    fn stage_meta<'a>(&'a self, skill_id: &str, stage: &str) -> Option<&'a Value> {
        self.vfx_declarations
            .as_ref()?
            .get("presentations")?
            .get(skill_id)?
            .get("stages")?
            .get(stage)
    }

    pub(crate) fn measure_text(&mut self, font: &Gd<Font>, text: &str, sz: i32) -> (f32, f32, f32) {
        let key = (text.to_owned(), sz);
        if let Some(&cached) = self.text_metrics.get(&key) {
            return cached;
        }
        if self.text_metrics.len() >= 1024 {
            self.text_metrics.clear();
        }
        let size = font.get_string_size_ex(text).font_size(sz).done();
        let ascent = font.get_ascent_ex().font_size(sz).done();
        let metrics = (size.x, size.y, ascent);
        self.text_metrics.insert(key, metrics);
        metrics
    }
}

fn frame_geometry(
    descriptor: &ui::Sprite,
    action: Option<&str>,
) -> (f32, f32, f32, f32, i64, i64, u64, String) {
    let act = action.and_then(|name| descriptor.actions.iter().find(|a| a.name == name));
    let fw = act.filter(|a| a.fw > 0.0).map_or(descriptor.fw, |a| a.fw);
    let fh = act.filter(|a| a.fh > 0.0).map_or(descriptor.fh, |a| a.fh);
    let cx = act.filter(|a| a.fw > 0.0).map_or(descriptor.cx, |a| a.cx);
    let cy = act.filter(|a| a.fh > 0.0).map_or(descriptor.cy, |a| a.cy);
    let dirs = act
        .filter(|a| a.dirs > 0)
        .map_or(descriptor.dirs, |a| a.dirs)
        .max(1);
    let frames = act.map_or(descriptor.frames, |a| a.frames).max(1);
    let frame_ms = act.map_or(descriptor.frame_ms, |a| a.frame_ms).max(40) as u64;
    let base = act
        .filter(|a| !a.frame_base.is_empty())
        .map_or(descriptor.frame_base.as_str(), |a| a.frame_base.as_str())
        .to_owned();
    (fw, fh, cx, cy, dirs, frames, frame_ms, base)
}

fn actor_frame_uri(
    descriptor: &ui::Sprite,
    direction: i64,
    action: Option<&str>,
    seconds: f64,
    frame_override: Option<usize>,
) -> Option<(String, f32, f32, f32, f32)> {
    let (fw, fh, cx, cy, dirs, frames, frame_ms, frame_base) = frame_geometry(descriptor, action);
    if frame_base.is_empty() || fw <= 0.0 || fh <= 0.0 {
        return None;
    }
    let frame_idx = if let Some(ov) = frame_override {
        (ov as u32).min((frames - 1) as u32)
    } else if action == Some("死亡") {
        (frames - 1) as u32
    } else {
        let FrameSelection::Active { frame, .. } = select_frame(
            (seconds * 1_000.0).max(0.0) as u64,
            frames as usize,
            frame_ms,
            Playback::Loop,
        ) else {
            return None;
        };
        frame as u32
    };
    let uri = crate::package_assets::generated_sprite_uri(
        &frame_base,
        action,
        &descriptor.extra,
        direction.rem_euclid(dirs) as u32,
        frame_idx,
        fw as u32,
        fh as u32,
        frames as u32,
        dirs as u32,
    )?;
    Some((uri, fw, fh, cx, cy))
}

fn active_local_act_frame(
    descriptor: Option<&ui::Sprite>,
    walker: &Walker,
    now_sec: f64,
) -> Option<usize> {
    if walker.act.is_empty() {
        return None;
    }
    let phase_ms = ((now_sec - walker.act_started_at).max(0.0) * 1_000.0).round() as u64;
    if walker.act_until.is_infinite() {
        source_actor_action_frame_held(descriptor, &walker.act, phase_ms)
    } else {
        source_actor_action_frame(descriptor, &walker.act, phase_ms)
    }
}

fn scene_object_rect(obj: &xlqy_core::MapSceneObject) -> Option<(f32, f32, f32, f32)> {
    let w = obj.x2 - obj.x1;
    let h = obj.y2 - obj.y1;
    if w <= 0 || h <= 0 {
        return None;
    }
    Some((obj.x1 as f32, obj.y1 as f32, obj.x2 as f32, obj.y2 as f32))
}

/// Exact `KmDotFont::DrawFontOutLine`: sub-pixel centered horizontally &
/// vertically around `center_screen`, with 4-neighbor `(-1,0),(1,0),(0,-1),(0,1)`
/// crisp black pixel outlines.
fn draw_centered_outlined_text(
    canvas: &mut Gd<Node2D>,
    font: &Gd<Font>,
    render_state: &mut WorldRenderState,
    center_screen: Vector2,
    text: &str,
    font_size: i32,
    color: Color,
) {
    if text.is_empty() {
        return;
    }
    // Phone: names and labels read ~25% larger than the desktop sizes.
    let sz = ((font_size * 5 / 4) & !1).max(14);
    let Some((line, half)) = render_state.text_lines.get(font, text, sz) else {
        return;
    };
    let at = center_screen - *half;
    let item = canvas.get_canvas_item();
    let outline = Color::from_rgba(0.0, 0.0, 0.0, color.a);
    for (ox, oy) in [(-1.0f32, 0.0f32), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        line.draw_ex(item, at + Vector2::new(ox, oy)).color(outline).done();
    }
    line.draw_ex(item, at).color(color).done();
}

pub fn vending_sign_world_rect(
    world_position: Vec2,
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: Option<&str>,
    has_guild: bool,
) -> (f32, f32, f32, f32) {
    let top = overlay_frame_top(world_position, descriptor, direction, action)
        - 40.0
        - if has_guild { 12.0 } else { 0.0 };
    let x1 = world_position.x - 60.0;
    (x1, top, x1 + VENDING_SIGN_WIDTH, top + VENDING_SIGN_HEIGHT)
}

enum QueuedOverlay {
    HpBar {
        wx: f32,
        overlay_top: f32,
        hp: i64,
        hp_max: i64,
        show_numbers: bool,
    },
    CenteredLabel {
        wx: f32,
        wy: f32,
        text: String,
        color: Color,
        font_px: i32,
    },
    VendingSign {
        rect: (f32, f32, f32, f32),
        ad_text: String,
        highlighted: bool,
    },
    SpeechBubble {
        wx: f32,
        wy: f32,
        text: String,
    },
}

struct ActiveVfxDraw {
    visual_idx: usize,
    placement: xlqy_core::SkillVisualPlacement,
    direction_dx: i32,
    direction_dy: i32,
}

#[allow(clippy::too_many_arguments)]
pub fn draw_world(
    canvas: &mut Gd<Node2D>,
    vp_w: f32,
    vp_h: f32,
    font: Option<&Gd<Font>>,
    in_game: bool,
    world: &ui::WorldSnapshot,
    model: &ui::UiModel,
    walker: &Walker,
    grid: &MapGrid,
    remote_positions: &[RemoteMotionPoint],
    remote_poses: &[(i64, u8, i64)],
    remote_lifts: &[i32],
    preparation: &CastPreparation,
    render_state: &mut WorldRenderState,
    tex_cache: &mut GodotTextureCache,
    now_sec: f64,
    now_ms: u64,
) {
    // Pregame dark backdrop — skip heavy world work while on Login/Select/Create!
    canvas.draw_rect(
        Rect2::from_components(0.0, 0.0, vp_w, vp_h),
        Color::from_rgb(0.05, 0.06, 0.08),
    );
    if !in_game || world.char.name.is_empty() {
        render_state.map_tiles_loaded = false;
        render_state.player_sprite_loaded = false;
        render_state.visible_sprites_loaded = false;
        render_state.map_stats = MapDrawStats::default();
        return;
    }

    render_state.ensure_vfx_manifest();

    let hero_pos = map_view::hero_draw_pos(walker, world);
    render_state.hero_motion.observe(walker.moving, hero_pos);
    let view = map_view::view_geometry(
        vp_w,
        vp_h,
        walker.view.zoom(),
        map_view::camera_follow(walker, world),
        grid.world_w,
        grid.world_h,
    );
    let ViewGeometry {
        scale,
        half_w,
        half_h,
        cam,
        ..
    } = view;

    let to_screen = |wx: f32, wy: f32| -> Vector2 {
        let p = view.world_to_screen(vp_w, vp_h, Vec2::new(wx, wy));
        Vector2::new(p.x, p.y)
    };

    let view_min_x = cam.x - half_w - MARGIN;
    let view_max_x = cam.x + half_w + MARGIN;
    let view_min_y = cam.y - half_h - MARGIN;
    let view_max_y = cam.y + half_h + MARGIN;

    let base_map = world.char.map.split('@').next().unwrap_or(&world.char.map);

    // ── 1. Ground Terrain Tiles ──────────────────────────────────────────────
    let mut stats = MapDrawStats::default();
    let mut tiles_all_ready = false;
    if grid.loaded_for == base_map
        && grid.tile_cols > 0
        && grid.tile_rows > 0
        && !grid.tile_base.is_empty()
    {
        tiles_all_ready = map_view::draw_ground(
            canvas,
            &mut render_state.ground,
            tex_cache,
            grid,
            &view,
            (vp_w, vp_h),
            &mut stats,
        );
    } else if grid.loaded_for == base_map && !grid.img.is_empty() && grid.world_w > 0.0 {
        stats.tiles_expected += 1;
        if tex_cache.is_failed(&grid.img) {
            stats.tiles_failed += 1;
        }
        if let Some((tex, _, _)) = tex_cache.get_or_request(&grid.img) {
            stats.tiles_drawn += 1;
            tiles_all_ready = true;
            let tl = to_screen(0.0, 0.0);
            let rect =
                Rect2::from_components(tl.x, tl.y, grid.world_w * scale, grid.world_h * scale);
            canvas.draw_texture_rect(&tex.upcast::<Texture2D>(), rect, false);
        }
    }

    if !tiles_all_ready && (grid.loaded_for != base_map || grid.tile_cols == 0) {
        let c0 = ((cam.x - half_w) / LOADING_GRID_CELL).floor() as i32;
        let c1 = ((cam.x + half_w) / LOADING_GRID_CELL).ceil() as i32;
        let r0 = ((cam.y - half_h) / LOADING_GRID_CELL).floor() as i32;
        let r1 = ((cam.y + half_h) / LOADING_GRID_CELL).ceil() as i32;
        for r in r0..=r1 {
            for c in c0..=c1 {
                let tl = to_screen(c as f32 * LOADING_GRID_CELL, r as f32 * LOADING_GRID_CELL);
                let col = if (r + c).rem_euclid(2) == 0 {
                    Color::from_rgb(0.10, 0.12, 0.10)
                } else {
                    Color::from_rgb(0.08, 0.10, 0.08)
                };
                canvas.draw_rect(
                    Rect2::from_components(
                        tl.x,
                        tl.y,
                        (LOADING_GRID_CELL - 1.0) * scale,
                        (LOADING_GRID_CELL - 1.0) * scale,
                    ),
                    col,
                );
            }
        }
    }
    render_state.map_tiles_loaded = tiles_all_ready;
    if tiles_all_ready && !render_state.hurt_digits_warmed {
        render_state.hurt_digits_warmed = true;
        for path in all_hurt_digit_paths() {
            tex_cache.prefetch(&path);
        }
        tex_cache.prefetch("assets/ui/items/vending-sign_f000.png");
    }

    // ── 2. Ground-layer Scene Props (`obj_ground`) ───────────────────────────
    map_view::advance_object_clocks(render_state, grid, &view, now_sec);
    for (idx, obj) in grid.obj_ground.iter().enumerate() {
        let Some((x1, y1, x2, y2)) = scene_object_rect(obj) else {
            continue;
        };
        if x2 < view_min_x || x1 > view_max_x || y2 < view_min_y || y1 > view_max_y {
            continue;
        }
        if obj.sprite.is_empty() {
            continue;
        }
        if let Some(tex) =
            map_view::object_texture(render_state, tex_cache, &mut stats, (true, idx), obj)
        {
            let tl = to_screen(x1, y1);
            let rect = Rect2::from_components(tl.x, tl.y, (x2 - x1) * scale, (y2 - y1) * scale);
            canvas.draw_texture_rect(&tex.upcast::<Texture2D>(), rect, false);
        }
    }

    map_view::draw_target_ring(
        canvas,
        tex_cache,
        (world, remote_positions, remote_lifts),
        model.locked_target_id.as_deref(),
        &to_screen,
        scale,
        now_ms,
    );

    // ── 3. `KmMapDraw::InsertObj` (`KmQuad::Compare`) Painter Order ──────────
    let hide_nearby_players = model.system_options[ui::SystemOption::HideNearbyPlayers.index()];
    let mut drawables: Vec<WorldDrawable> = Vec::with_capacity(128);
    for (idx, obj) in grid.obj_scene.iter().enumerate() {
        let Some((x1, y1, x2, y2)) = scene_object_rect(obj) else {
            continue;
        };
        if x2 < view_min_x || x1 > view_max_x || y2 < view_min_y || y1 > view_max_y {
            continue;
        }
        drawables.push(WorldDrawable {
            quad: scene_object_quad(obj).unwrap_or_else(|| source_quad_at(obj.x, obj.y)),
            kind: DrawableKind::SceneObj(idx),
        });
    }

    // Pre-evaluate remote state clock & corpse fade for every entity so off-screen
    // transitions remain smooth and `CorpsePresentation::Removed` skips drawing.
    let mut remote_corpse_fade: Vec<CorpsePresentation> = Vec::with_capacity(world.entities.len());
    let mut remote_phase_ms: Vec<u64> = Vec::with_capacity(world.entities.len());
    for (idx, ent) in world.entities.iter().enumerate() {
        let (_, _, st) = remote_poses
            .get(idx)
            .copied()
            .unwrap_or((ent.direction, ent.appearance_action, ent.state));
        let phase = render_state.state_clock.phase_ms(&ent.id, st, now_ms);
        let fade = render_state.corpse_fade.observe(
            &ent.id,
            st,
            ent.sprite.as_ref().is_some_and(|s| s.corpse_fades),
            now_ms,
        );
        remote_phase_ms.push(phase);
        remote_corpse_fade.push(fade);

        if fade == CorpsePresentation::Removed {
            continue;
        }
        if ent.kind == "player" && hide_nearby_players {
            continue;
        }
        let pos = remote_positions
            .get(idx)
            .map(|p| Vec2::new(p.x, p.y))
            .unwrap_or_else(|| Vec2::new(ent.x as f32, ent.y as f32));
        if pos.x < view_min_x || pos.x > view_max_x || pos.y < view_min_y || pos.y > view_max_y {
            continue;
        }
        let ground_y = pos.y as i32 + remote_lifts.get(idx).copied().unwrap_or(0);
        drawables.push(WorldDrawable {
            quad: source_quad_at(pos.x as i32, ground_y),
            kind: DrawableKind::RemoteActor(idx),
        });
    }

    for (idx, portal) in world.portals.iter().enumerate() {
        if (portal.x as f32) >= view_min_x
            && (portal.x as f32) <= view_max_x
            && (portal.y as f32) >= view_min_y
            && (portal.y as f32) <= view_max_y
        {
            drawables.push(WorldDrawable {
                quad: source_quad_at(portal.x as i32, portal.y as i32),
                kind: DrawableKind::Portal(idx),
            });
        }
    }
    drawables.push(WorldDrawable {
        quad: source_quad_at(hero_pos.x as i32, hero_pos.y as i32),
        kind: DrawableKind::LocalPlayer,
    });

    let ordered_world = source_painter_order(drawables);

    // Compute active VFX placements & interleave via `layer_effects_into_order`
    let local_actor_id = format!("entity/player/{}", world.char.name);
    let local_mounted_flag = world.char.mount
        || world
            .char
            .sprite
            .as_ref()
            .is_some_and(|s| s.frame_base.trim_start_matches('/').starts_with("mount/"));
    let local_vfx_lift = walker
        .jump
        .as_ref()
        .map_or(if local_mounted_flag { 60 } else { 0 }, |j| j.flight.z());

    let actor_lookup = |id: &str| -> Option<(SkillVisualPoint, i32)> {
        let clamp = |v: f32| v.clamp(0.0, f32::from(u16::MAX)) as u16;
        if id == local_actor_id {
            Some((
                SkillVisualPoint {
                    x: clamp(hero_pos.x),
                    y: clamp(hero_pos.y),
                },
                local_vfx_lift,
            ))
        } else {
            let idx = world.entities.iter().position(|e| e.id == id)?;
            let pos = remote_positions
                .get(idx)
                .map(|p| Vec2::new(p.x, p.y))
                .unwrap_or_else(|| Vec2::new(world.entities[idx].x as f32, world.entities[idx].y as f32));
            let ent = &world.entities[idx];
            let (_, _, st) = remote_poses
                .get(idx)
                .copied()
                .unwrap_or((ent.direction, ent.appearance_action, ent.state));
            let j_lift = remote_lifts.get(idx).copied().unwrap_or(0);
            let ground_y = pos.y + j_lift as f32;
            let mounted = matches!(st, 4 | 5)
                || ent
                    .sprite
                    .as_ref()
                    .is_some_and(|s| s.frame_base.trim_start_matches('/').starts_with("mount/"));
            let lift = if j_lift > 0 {
                j_lift
            } else if mounted {
                60
            } else {
                0
            };
            Some((
                SkillVisualPoint {
                    x: clamp(pos.x),
                    y: clamp(ground_y),
                },
                lift,
            ))
        }
    };

    let mut active_vfx_draws: Vec<ActiveVfxDraw> = Vec::new();
    let mut vfx_order_inputs: Vec<(SourceQuad, Option<EffectOwnerLayer>)> = Vec::new();
    for (v_idx, visual) in render_state.vfx_machine.active().iter().enumerate() {
        if visual.map_id != world.char.map || now_ms < visual.started_at_ms {
            continue;
        }
        let stage_name = skill_stage_name(visual.stage);
        let geom = render_state
            .stage_meta(&visual.skill_id, stage_name)
            .map(skill_stage_geometry)
            .unwrap_or_default();
        let placement = visual.placement_with_lift_at(now_ms, &actor_lookup);
        let fx = placement.x as f32;
        let fy = placement.y as f32;
        if fx < view_min_x || fx > view_max_x || fy < view_min_y || fy > view_max_y {
            continue;
        }
        let (direction_dx, direction_dy) =
            visual.direction_vector_at(|id| actor_lookup(id).map(|(pt, _)| pt));
        let owner_layer = visual.actor_effect_layer.as_ref().and_then(|layer| {
            let owner = if layer.owner_id == local_actor_id {
                Some(DrawableKind::LocalPlayer)
            } else {
                world
                    .entities
                    .iter()
                    .position(|e| e.id == layer.owner_id)
                    .map(DrawableKind::RemoteActor)
            }?;
            Some(EffectOwnerLayer {
                owner,
                behind: layer.behind,
            })
        });
        vfx_order_inputs.push((effect_quad(placement, &geom), owner_layer));
        active_vfx_draws.push(ActiveVfxDraw {
            visual_idx: v_idx,
            placement,
            direction_dx,
            direction_dy,
        });
    }

    let final_order = layer_effects_into_order(ordered_world, vfx_order_inputs);

    // System options for overlays
    let show_char_name = model.system_options[ui::SystemOption::CharacterName.index()];
    let show_char_life = model.system_options[ui::SystemOption::CharacterLife.index()];
    let show_guild_title = model.system_options[ui::SystemOption::GuildTitle.index()];
    let show_item_name = model.system_options[ui::SystemOption::ItemName.index()];
    let show_overhead_chat = model.system_options[ui::SystemOption::OverheadChat.index()];
    let show_life_numbers = model.assistant.config.show_life;
    let viewer_find_hide = walker.control.finding_hidden() || world.control.find_hide_seconds > 0;
    let font_px_12 = (12.0 * scale).round().clamp(12.0, 24.0) as i32;

    let mut all_actors_ready = true;
    let mut local_ready = false;
    let mut overlays: Vec<QueuedOverlay> = Vec::with_capacity(64);

    for item in final_order {
        match item {
            OrderedItem::World(DrawableKind::SceneObj(idx)) => {
                let obj = &grid.obj_scene[idx];
                if let Some((x1, y1, x2, y2)) = scene_object_rect(obj) {
                    if !obj.sprite.is_empty() {
                        if let Some(tex) = map_view::object_texture(
                            render_state,
                            tex_cache,
                            &mut stats,
                            (false, idx),
                            obj,
                        ) {
                            let tl = to_screen(x1, y1);
                            canvas.draw_texture_rect(
                                &tex.upcast::<Texture2D>(),
                                Rect2::from_components(
                                    tl.x,
                                    tl.y,
                                    (x2 - x1) * scale,
                                    (y2 - y1) * scale,
                                ),
                                false,
                            );
                        }
                    }
                }
            }
            OrderedItem::World(DrawableKind::Portal(idx)) => {
                // Like the desktop client: only the destination label, centred
                // on the portal and painted in the shared draw order.
                let portal = &world.portals[idx];
                if let Some(f) = font {
                    let sp = to_screen(portal.x as f32, portal.y as f32);
                    map_view::draw_portal_label(
                        canvas,
                        f,
                        render_state,
                        sp,
                        &portal.to,
                        font_px_12,
                    );
                }
            }
            OrderedItem::World(DrawableKind::LocalPlayer) => {
                let mounted = world.char.mount && world.char.mount_sprite.is_some();
                let desc = if mounted {
                    world.char.mount_sprite.as_ref()
                } else {
                    world.char.sprite.as_ref()
                };
                let dir = i64::from(walker.shown_direction());
                let prep_act = preparation.active.as_ref().map(|a| a.actor_action.as_str());
                let (action, pose_source) = local_action(LocalPoseInput {
                    dead: world.char.dead,
                    on_sale: world.on_sale,
                    mounted,
                    moving: walker.moving,
                    preparation_action: prep_act,
                    act: &walker.act,
                });

                let frame_override = match pose_source {
                    PoseSource::Death => {
                        let phase = render_state.pose_clock.phase_ms("player.local", "死亡", now_ms);
                        source_actor_action_frame_held(desc, "死亡", phase)
                    }
                    PoseSource::Preparation => preparation.active.as_ref().and_then(|a| {
                        let phase = now_ms.saturating_sub(a.started_at_ms);
                        source_actor_action_frame_held(desc, action, phase)
                    }),
                    PoseSource::Act => active_local_act_frame(desc, walker, now_sec),
                    PoseSource::Locomotion => desc.map(|d| {
                        render_state
                            .pose_clock
                            .frame("player.local", d, action, now_ms)
                    }),
                    PoseSource::Sale => None,
                };

                if mounted || walker.jump.is_some() {
                    draw_ground_shadow(canvas, &to_screen, hero_pos, scale);
                }

                let draw_pos = walker
                    .jump
                    .as_ref()
                    .map_or(hero_pos, |j| Vec2::new(hero_pos.x, hero_pos.y - j.flight.z() as f32));
                let stealth_opacity =
                    if walker.control.hidden() || world.control.hide_seconds > 0 {
                        0.5
                    } else {
                        1.0
                    };
                let modulate = Color::from_rgba(1.0, 1.0, 1.0, stealth_opacity);

                local_ready = draw_actor_sprite(
                    canvas,
                    "actor.player.local",
                    desc,
                    None,
                    "player",
                    dir,
                    Some(action),
                    frame_override,
                    draw_pos,
                    &to_screen,
                    scale,
                    now_sec,
                    modulate,
                    render_state,
                    tex_cache,
                );
                draw_cloth_effect(
                    canvas,
                    desc,
                    Some(action),
                    draw_pos,
                    &to_screen,
                    scale,
                    now_sec,
                    modulate,
                    tex_cache,
                );

                let overlay_top = overlay_frame_top(draw_pos, desc, dir, Some(action));
                let (local_show_life, local_show_guild) = actor_overlay_visibility(
                    world.char.dead,
                    "player",
                    show_char_life,
                    show_guild_title,
                );
                if local_show_life && world.char.life[1] > 0 {
                    overlays.push(QueuedOverlay::HpBar {
                        wx: draw_pos.x,
                        overlay_top,
                        hp: world.char.life[0],
                        hp_max: world.char.life[1],
                        show_numbers: show_life_numbers,
                    });
                }
                if show_char_name {
                    overlays.push(QueuedOverlay::CenteredLabel {
                        wx: draw_pos.x,
                        wy: overlay_top - 14.0,
                        text: player_label(&world.char.name, i64::from(world.char.pk_mode)),
                        color: player_color(world.char.asc_class, world.char.honor),
                        font_px: font_px_12,
                    });
                }
                let has_visible_guild = if let Some(gl) = local_show_guild
                    .then(|| guild_label(&world.char.guild_name, &world.char.guild_title))
                    .flatten()
                {
                    overlays.push(QueuedOverlay::CenteredLabel {
                        wx: draw_pos.x,
                        wy: overlay_top - 26.0,
                        text: gl,
                        color: rgb8(0, 219, 255),
                        font_px: font_px_12,
                    });
                    true
                } else {
                    false
                };
                if world.on_sale {
                    let ad = if world.sale_ad.is_empty() {
                        format!("{}的摊位", world.char.name)
                    } else {
                        world.sale_ad.clone()
                    };
                    overlays.push(QueuedOverlay::VendingSign {
                        rect: vending_sign_world_rect(
                            hero_pos,
                            world.char.sprite.as_ref(),
                            dir,
                            Some("打坐"),
                            false,
                        ),
                        ad_text: ad,
                        highlighted: false,
                    });
                }
                if show_overhead_chat && !world.char.dead {
                    if let Some(bubble_txt) =
                        render_state.overhead_chat.active_text(&world.char.name, now_sec)
                    {
                        overlays.push(QueuedOverlay::SpeechBubble {
                            wx: draw_pos.x,
                            wy: bubble_world_y(overlay_top, has_visible_guild, world.on_sale),
                            text: bubble_txt.to_owned(),
                        });
                    }
                }
            }
            OrderedItem::World(DrawableKind::RemoteActor(idx)) => {
                let ent = &world.entities[idx];
                let (proj_dir, proj_app, proj_state) = remote_poses
                    .get(idx)
                    .copied()
                    .unwrap_or((ent.direction, ent.appearance_action, ent.state));
                let mut proj_ent = ent.clone();
                proj_ent.direction = proj_dir;
                proj_ent.appearance_action = proj_app;
                proj_ent.state = proj_state;

                let pos = remote_positions
                    .get(idx)
                    .map(|p| Vec2::new(p.x, p.y))
                    .unwrap_or_else(|| Vec2::new(ent.x as f32, ent.y as f32));
                let j_lift = remote_lifts.get(idx).copied().unwrap_or(0);
                let phase_ms = remote_phase_ms.get(idx).copied().unwrap_or(0);
                let fade = remote_corpse_fade
                    .get(idx)
                    .copied()
                    .unwrap_or(CorpsePresentation::Opaque);

                let (entity_action, action_frame) = remote_pose(
                    &proj_ent,
                    phase_ms,
                    &mut render_state.one_shot_clips,
                    now_ms,
                );
                let dead = proj_ent.state == 8
                    || proj_ent.kind == "corpse"
                    || crate::corpse_peeling::is_dead_enemy(&proj_ent);

                let is_teammate = proj_ent.kind == "player"
                    && world.team.members.iter().any(|m| m.name == proj_ent.name);
                let stealth_alpha =
                    xlqy_core::entity_stealth_alpha(&proj_ent, viewer_find_hide, is_teammate);
                if stealth_alpha == 1 {
                    continue; // completely hidden stealth actor
                }

                let remote_mounted = proj_ent.kind == "player"
                    && (matches!(proj_ent.state, 4 | 5)
                        || proj_ent
                            .sprite
                            .as_ref()
                            .is_some_and(|s| s.frame_base.trim_start_matches('/').starts_with("mount/")));
                if remote_mounted || (proj_ent.kind == "player" && j_lift > 0) {
                    draw_ground_shadow(
                        canvas,
                        &to_screen,
                        Vec2::new(pos.x, pos.y + j_lift as f32),
                        scale,
                    );
                }

                let mut opacity = match fade {
                    CorpsePresentation::Fading(a) => a,
                    CorpsePresentation::Opaque => 1.0,
                    CorpsePresentation::Removed => 0.0,
                };
                if stealth_alpha > 0 {
                    opacity = f32::from(stealth_alpha) / 32.0;
                }
                let selected = model.locked_target_id.as_deref() == Some(ent.id.as_str());
                // Exact `KmObj` `m_Blend = 1` brighten on locked/selected living target
                let rgb_mult = if selected && !dead { 1.41 } else { 1.0 };
                let modulate = Color::from_rgba(rgb_mult, rgb_mult, rgb_mult, opacity);

                let ready = draw_actor_sprite(
                    canvas,
                    &ent.id,
                    proj_ent.sprite.as_ref(),
                    Some(proj_ent.item_icon.as_str()),
                    &proj_ent.kind,
                    proj_ent.direction,
                    entity_action,
                    action_frame,
                    pos,
                    &to_screen,
                    scale,
                    now_sec,
                    modulate,
                    render_state,
                    tex_cache,
                );
                if !ready {
                    all_actors_ready = false;
                }
                draw_cloth_effect(
                    canvas,
                    proj_ent.sprite.as_ref(),
                    entity_action,
                    pos,
                    &to_screen,
                    scale,
                    now_sec,
                    Color::from_rgba(1.0, 1.0, 1.0, opacity),
                    tex_cache,
                );

                // Animated 10-frame NPC task mark (`assets/ui/tasks/{asset_id}_f000..009.png`)
                if proj_ent.kind == "npc"
                    && proj_ent.interaction == EntityInteraction::Talk
                    && proj_ent.state != 8
                {
                    if let Some(mark) =
                        crate::runtime::inbox::npc_task_marks::mark(&world.char.map, &proj_ent.name)
                    {
                        draw_npc_task_mark(
                            canvas,
                            mark,
                            proj_ent.sprite.as_ref(),
                            proj_ent.direction,
                            entity_action,
                            pos,
                            &to_screen,
                            scale,
                            now_sec,
                            tex_cache,
                        );
                    }
                }

                let overlay_top =
                    overlay_frame_top(pos, proj_ent.sprite.as_ref(), proj_ent.direction, entity_action);
                let stealthed = stealth_alpha > 0;
                let (remote_show_life, remote_show_guild) = if stealthed {
                    (false, false)
                } else {
                    actor_overlay_visibility(dead, &proj_ent.kind, show_char_life, show_guild_title)
                };

                if remote_show_life && proj_ent.hp_max > 0 {
                    overlays.push(QueuedOverlay::HpBar {
                        wx: pos.x,
                        overlay_top,
                        hp: proj_ent.hp,
                        hp_max: proj_ent.hp_max,
                        show_numbers: show_life_numbers,
                    });
                }

                if !stealthed
                    && actor_name_visible(&proj_ent.kind, show_char_name, show_item_name, selected)
                {
                    if let Some(lbl) = entity_label(&proj_ent) {
                        overlays.push(QueuedOverlay::CenteredLabel {
                            wx: pos.x,
                            wy: overlay_top - 14.0,
                            text: lbl,
                            color: name_color(&proj_ent),
                            font_px: font_px_12,
                        });
                    }
                }

                let has_visible_guild = if let Some(gl) = remote_show_guild
                    .then(|| guild_label(&proj_ent.guild_name, &proj_ent.guild_title))
                    .flatten()
                {
                    overlays.push(QueuedOverlay::CenteredLabel {
                        wx: pos.x,
                        wy: overlay_top - 26.0,
                        text: gl,
                        color: rgb8(0, 219, 255),
                        font_px: font_px_12,
                    });
                    true
                } else {
                    false
                };

                if proj_ent.on_sale {
                    let ad = if proj_ent.sale_ad.is_empty() {
                        format!("{}的摊位", proj_ent.name)
                    } else {
                        proj_ent.sale_ad.clone()
                    };
                    overlays.push(QueuedOverlay::VendingSign {
                        rect: vending_sign_world_rect(
                            pos,
                            proj_ent.sprite.as_ref(),
                            proj_ent.direction,
                            Some("打坐"),
                            !proj_ent.guild_name.is_empty(),
                        ),
                        ad_text: ad,
                        highlighted: selected,
                    });
                }

                if show_overhead_chat && proj_ent.kind == "player" && !dead {
                    if let Some(bubble_txt) =
                        render_state.overhead_chat.active_text(&proj_ent.name, now_sec)
                    {
                        overlays.push(QueuedOverlay::SpeechBubble {
                            wx: pos.x,
                            wy: bubble_world_y(overlay_top, has_visible_guild, proj_ent.on_sale),
                            text: bubble_txt.to_owned(),
                        });
                    }
                }
            }
            OrderedItem::Vfx(draw_idx) => {
                let vdraw = &active_vfx_draws[draw_idx];
                let Some(visual) = render_state.vfx_machine.active().get(vdraw.visual_idx) else {
                    continue;
                };
                let stage_name = skill_stage_name(visual.stage);
                let Some(meta) = render_state.stage_meta(&visual.skill_id, stage_name) else {
                    continue;
                };
                let Some(frames) = meta["frames"].as_array().filter(|f| !f.is_empty()) else {
                    continue;
                };
                let frame_ms = meta["frame_ms"].as_u64().unwrap_or(120).max(1);
                let playback = match visual.playback {
                    xlqy_core::SkillVisualPlayback::Once => Playback::Once,
                    _ => Playback::Loop,
                };
                let geom = skill_stage_geometry(meta);
                let (dir_row, per_dir) = stage_rows_with_direction(
                    visual,
                    &geom,
                    frames.len(),
                    vdraw.direction_dx,
                    vdraw.direction_dy,
                );
                let FrameSelection::Active {
                    frame: local_frame, ..
                } = select_frame(
                    now_ms.saturating_sub(visual.started_at_ms),
                    per_dir,
                    frame_ms,
                    playback,
                )
                else {
                    continue;
                };
                let frame_idx = (dir_row * per_dir + local_frame).min(frames.len() - 1);
                if let Some(url) = frames[frame_idx].as_str() {
                    if let Some((tex, tw, th)) = tex_cache.get_or_request(url) {
                        let w = geom.width.unwrap_or(tw as f64) as f32;
                        let h = geom.height.unwrap_or(th as f64) as f32;
                        let cx = geom.center_x.unwrap_or(w as f64 * 0.5) as f32;
                        let cy = geom.center_y.unwrap_or(h as f64 * 0.5) as f32;
                        let wx = vdraw.placement.x as f32;
                        let wy = (vdraw.placement.y - vdraw.placement.lift) as f32;
                        let tl = to_screen(wx - cx, wy - cy);
                        canvas.draw_texture_rect(
                            &tex.upcast::<Texture2D>(),
                            Rect2::from_components(tl.x, tl.y, w * scale, h * scale),
                            false,
                        );
                    }
                }
            }
        }
    }

    render_state.player_sprite_loaded = local_ready;
    render_state.visible_sprites_loaded = local_ready && all_actors_ready;

    // ── 4. Overhead HP Bars, Nameplates, Guilds, Vending Signs, & Speech Bubbles ──
    // All bars before the first text: the renderer joins neighbours that use
    // the same picture into one draw call, and bar, name, bar, name never do.
    for ov in &overlays {
        if let QueuedOverlay::HpBar { wx, overlay_top, hp, hp_max, .. } = *ov {
            draw_source_hp_bar(canvas, &to_screen, wx, overlay_top, hp, hp_max, scale);
        }
    }
    for ov in overlays {
        match ov {
            QueuedOverlay::HpBar {
                wx,
                overlay_top,
                hp,
                hp_max,
                show_numbers,
            } => {
                if show_numbers {
                    if let Some(f) = font {
                        let col = source_life_color(hp, hp_max);
                        let sp = to_screen(wx, overlay_top + 2.0);
                        draw_centered_outlined_text(
                            canvas,
                            f,
                            render_state,
                            sp,
                            &format!("{hp}/{hp_max}"),
                            font_px_12,
                            col,
                        );
                    }
                }
            }
            QueuedOverlay::CenteredLabel {
                wx,
                wy,
                text,
                color,
                font_px,
            } => {
                if let Some(f) = font {
                    let sp = to_screen(wx, wy);
                    draw_centered_outlined_text(
                        canvas,
                        f,
                        render_state,
                        sp,
                        &text,
                        font_px,
                        color,
                    );
                }
            }
            QueuedOverlay::VendingSign {
                rect: (x1, y1, x2, y2),
                ad_text,
                highlighted,
            } => {
                let tl = to_screen(x1, y1);
                let dst = Rect2::from_components(
                    tl.x,
                    tl.y,
                    (x2 - x1) * scale,
                    (y2 - y1) * scale,
                );
                if let Some((tex, _, _)) =
                    tex_cache.get_or_request("assets/ui/items/vending-sign_f000.png")
                {
                    canvas.draw_texture_rect(&tex.upcast::<Texture2D>(), dst, false);
                } else {
                    canvas.draw_rect(dst, Color::from_rgba(0.10, 0.16, 0.12, 0.88));
                }
                if let Some(f) = font {
                    let center_sp = to_screen((x1 + x2) * 0.5, (y1 + y2) * 0.5);
                    let col = if highlighted {
                        rgb8(255, 255, 50)
                    } else {
                        rgb8(50, 255, 50)
                    };
                    draw_centered_outlined_text(
                        canvas,
                        f,
                        render_state,
                        center_sp,
                        &ad_text,
                        font_px_12,
                        col,
                    );
                }
            }
            QueuedOverlay::SpeechBubble { wx, wy, text } => {
                if let Some(f) = font {
                    let sz = (font_px_12 & !1).max(12);
                    let (tw, _, _) = render_state.measure_text(f, &text, sz);
                    let center_sp = to_screen(wx, wy);
                    let bw = tw + BUBBLE_PAD_X * 2.0 * scale;
                    let bh = BUBBLE_HEIGHT * scale;
                    canvas.draw_rect(
                        Rect2::from_components(
                            center_sp.x - bw * 0.5,
                            center_sp.y - bh * 0.5,
                            bw,
                            bh,
                        ),
                        Color::from_rgba(0.0, 0.0, 0.0, 0.58),
                    );
                    draw_centered_outlined_text(
                        canvas,
                        f,
                        render_state,
                        center_sp,
                        &text,
                        sz,
                        rgb8(255, 255, 132),
                    );
                }
            }
        }
    }

    // ── 5. `KmHurtEffect` Bitmap Hurt & Experience Digits ────────────────────
    if !render_state.hurt_state.floaters.is_empty() {
        let floaters = render_state.hurt_state.floaters.clone();
        for floater in &floaters {
            let (rise, alpha) = hurt_motion(floater.age);
            if alpha <= 0.0 {
                continue;
            }
            let modulate = Color::from_rgba(1.0, 1.0, 1.0, alpha);
            let (factor, pivot) = magnify(floater, rise);
            for mut glyph in hurt_layout(floater, rise) {
                glyph.top_left = pivot + (glyph.top_left - pivot) * factor;
                let path = glyph_path(&glyph);
                let size = factor
                    * if glyph.frame.is_some() {
                        DIGIT_SIZE
                    } else {
                        EXP_LABEL_SIZE
                    };
                if let Some((tex, _, _)) = tex_cache.get_or_request(&path) {
                    let tl = to_screen(glyph.top_left.x, glyph.top_left.y);
                    let dst = Rect2::from_components(tl.x, tl.y, size.x * scale, size.y * scale);
                    canvas
                        .draw_texture_rect_ex(&tex.upcast::<Texture2D>(), dst, false)
                        .modulate(modulate)
                        .done();
                } else if let Some(f) = font {
                    if let Some(d) = glyph.frame {
                        let sp = to_screen(
                            glyph.top_left.x + size.x * 0.5,
                            glyph.top_left.y + size.y * 0.5,
                        );
                        let fallback_col = match glyph.kind {
                            1 => Color::from_rgba(1.0, 0.25, 0.22, alpha),
                            3 => Color::from_rgba(0.35, 0.95, 0.45, alpha),
                            _ => Color::from_rgba(1.0, 0.86, 0.22, alpha),
                        };
                        draw_centered_outlined_text(
                            canvas,
                            f,
                            render_state,
                            sp,
                            &d.to_string(),
                            font_px_12,
                            fallback_col,
                        );
                    }
                }
            }
        }
    }

    // ── 6. Screen Fade, then 过关特效 Fireworks above it ──────────────────────
    if render_state.screen_fade_alpha > 0.01 {
        canvas.draw_rect(
            Rect2::from_components(0.0, 0.0, vp_w, vp_h),
            Color::from_rgba(0.0, 0.0, 0.0, render_state.screen_fade_alpha),
        );
    }
    crate::fireworks::draw(canvas, font, render_state, (vp_w, vp_h), now_sec);
    render_state.map_stats = stats;
}

fn draw_ground_shadow(
    canvas: &mut Gd<Node2D>,
    to_screen: &impl Fn(f32, f32) -> Vector2,
    ground_pos: Vec2,
    scale: f32,
) {
    let sp = to_screen(ground_pos.x, ground_pos.y);
    let w = 42.0 * scale;
    let h = 16.0 * scale;
    canvas.draw_rect(
        Rect2::from_components(sp.x - w * 0.5, sp.y - h * 0.5, w, h),
        Color::from_rgba(0.0, 0.0, 0.0, 0.35),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_cloth_effect(
    canvas: &mut Gd<Node2D>,
    descriptor: Option<&ui::Sprite>,
    action: Option<&str>,
    world_pos: Vec2,
    to_screen: &impl Fn(f32, f32) -> Vector2,
    scale: f32,
    now_sec: f64,
    modulate: Color,
    tex_cache: &mut GodotTextureCache,
) {
    let Some(desc) = descriptor else {
        return;
    };
    let fb = desc.frame_base.trim_start_matches('/');
    let mounted = fb.starts_with("mount/");
    if !mounted && !fb.starts_with("player/") {
        return;
    }
    let Some(app) = parse_equipment_appearance(&desc.extra) else {
        return;
    };
    let act_name = action.unwrap_or(if mounted { "骑站" } else { "站立" });
    let (_, frame_ms) = clip_timing(desc, act_name);
    let ticks = (now_sec.max(0.0) * 1_000.0) as u64 / frame_ms.max(1);
    let Some(frame) = player::cloth_effect_frame(app.cloth_class, ticks) else {
        return;
    };
    let drop_y = if mounted {
        -MOUNTED_Z
    } else if act_name == "打坐" {
        player::SITTING_DROP
    } else {
        0.0
    };
    let sheet_path = format!("assets/{}", frame.sheet);
    if let Some((tex, _, _)) = tex_cache.get_or_request(&sheet_path) {
        let tl = to_screen(
            world_pos.x - frame.center_x as f32,
            world_pos.y + drop_y - frame.center_y as f32,
        );
        let dst = Rect2::from_components(
            tl.x,
            tl.y,
            frame.width as f32 * scale,
            frame.height as f32 * scale,
        );
        let src = Rect2::from_components(
            frame.x as f32,
            frame.y as f32,
            frame.width as f32,
            frame.height as f32,
        );
        canvas
            .draw_texture_rect_region_ex(&tex.upcast::<Texture2D>(), dst, src)
            .modulate(modulate)
            .done();
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_npc_task_mark(
    canvas: &mut Gd<Node2D>,
    kind: NpcTaskMarkKind,
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: Option<&str>,
    world_pos: Vec2,
    to_screen: &impl Fn(f32, f32) -> Vector2,
    scale: f32,
    now_sec: f64,
    tex_cache: &mut GodotTextureCache,
) {
    let top = overlay_frame_top(world_pos, descriptor, direction, action);
    let frame_ms = descriptor.map_or(160, |d| clip_timing(d, action.unwrap_or("站立")).1);
    let ticks = (now_sec.max(0.0) * 1_000.0) as u64 / frame_ms.max(1);
    let frame = ticks % MARK_FRAMES;
    let url = format!("assets/ui/tasks/{}_f{frame:03}.png", kind.asset_id());
    if frame + 1 < MARK_FRAMES {
        tex_cache.prefetch(&format!(
            "assets/ui/tasks/{}_f{:03}.png",
            kind.asset_id(),
            frame + 1
        ));
    }
    if let Some((tex, _, _)) = tex_cache.get_or_request(&url) {
        let center_sp = to_screen(world_pos.x, top - MARK_ABOVE_FRAME_TOP);
        let sz = 32.0 * scale;
        canvas.draw_texture_rect(
            &tex.upcast::<Texture2D>(),
            Rect2::from_components(center_sp.x - sz * 0.5, center_sp.y - sz * 0.5, sz, sz),
            false,
        );
    }
}

/// A held pose keeps a whole texture outside the cache budget, so it goes with
/// its actor. Only the player is not in the entity list.
fn held_pose_stays(visual_key: &str, visible_ids: &HashSet<&str>) -> bool {
    visual_key == "actor.player.local" || visible_ids.contains(visual_key)
}

#[allow(clippy::too_many_arguments)]
fn draw_actor_sprite(
    canvas: &mut Gd<Node2D>,
    visual_key: &str,
    descriptor: Option<&ui::Sprite>,
    direct_icon: Option<&str>,
    actor_kind: &str,
    direction: i64,
    action: Option<&str>,
    frame_override: Option<usize>,
    world_pos: Vec2,
    to_screen: &impl Fn(f32, f32) -> Vector2,
    scale: f32,
    now_sec: f64,
    modulate: Color,
    render_state: &mut WorldRenderState,
    tex_cache: &mut GodotTextureCache,
) -> bool {
    if let Some(icon) = direct_icon.filter(|s| !s.is_empty()) {
        if let Some((tex, _, _)) = tex_cache.get_or_request(icon) {
            let sz = 32.0 * scale;
            let sp = to_screen(world_pos.x, world_pos.y);
            let rect = Rect2::from_components(sp.x - sz * 0.5, sp.y - sz, sz, sz);
            canvas
                .draw_texture_rect_ex(&tex.upcast::<Texture2D>(), rect, false)
                .modulate(modulate)
                .done();
            return true;
        }
        let sp = to_screen(world_pos.x, world_pos.y);
        canvas.draw_rect(
            Rect2::from_components(
                sp.x - 8.0 * scale,
                sp.y - 16.0 * scale,
                16.0 * scale,
                16.0 * scale,
            ),
            Color::from_rgb(0.95, 0.80, 0.30),
        );
        return false;
    }

    if let Some(desc) = descriptor {
        let identity = format!("{}|{}", desc.frame_base, desc.extra);
        if let Some((uri, fw, fh, cx, cy)) =
            actor_frame_uri(desc, direction, action, now_sec, frame_override)
        {
            if visual_key == "actor.player.local" && action != Some("死亡") {
                let next_ov = frame_override.map(|f| f + 1);
                if let Some((next_uri, _, _, _, _)) =
                    actor_frame_uri(desc, direction, action, now_sec + 0.085, next_ov)
                {
                    if next_uri != uri {
                        tex_cache.prefetch(&next_uri);
                    }
                }
            }
            if let Some((tex, _, _)) = tex_cache.get_or_request(&uri) {
                render_state.fallback_tex.insert(
                    visual_key.to_owned(),
                    (identity, tex.clone(), fw as u32, fh as u32, cx, cy),
                );
                if action == Some("死亡") {
                    if let Some([left, top, right, bottom]) = tex_cache.visible_box(&uri) {
                        let centre = Vec2::new(cx, cy);
                        render_state.corpse_boxes.insert(
                            visual_key.to_owned(),
                            (
                                Vec2::new(left as f32, top as f32) - centre,
                                Vec2::new(right as f32, bottom as f32) - centre,
                            ),
                        );
                    }
                }
                let tl = to_screen(world_pos.x - cx, world_pos.y - cy);
                let rect = Rect2::from_components(tl.x, tl.y, fw * scale, fh * scale);
                canvas
                    .draw_texture_rect_ex(&tex.upcast::<Texture2D>(), rect, false)
                    .modulate(modulate)
                    .done();
                return true;
            }
            if action != Some("死亡") {
                if let Some((fb_id, fb_tex, fb_w, fb_h, fb_cx, fb_cy)) =
                    render_state.fallback_tex.get(visual_key)
                {
                    if fb_id == &identity {
                        let tl = to_screen(world_pos.x - *fb_cx, world_pos.y - *fb_cy);
                        let rect = Rect2::from_components(
                            tl.x,
                            tl.y,
                            (*fb_w as f32) * scale,
                            (*fb_h as f32) * scale,
                        );
                        canvas
                            .draw_texture_rect_ex(&fb_tex.clone().upcast::<Texture2D>(), rect, false)
                            .modulate(modulate)
                            .done();
                        return true;
                    }
                }
            }
        }
    }

    // Grounded silhouette before first frame streams in
    let (ph_col, ph_w, ph_h) = if visual_key == "actor.player.local" {
        (Color::from_rgba(0.92, 0.78, 0.35, 0.65), 26.0, 44.0)
    } else {
        match actor_kind {
            "player" => (Color::from_rgba(0.45, 0.80, 0.95, 0.55), 26.0, 44.0),
            "enemy" | "corpse" => (Color::from_rgba(0.88, 0.32, 0.30, 0.55), 28.0, 40.0),
            "npc" => (Color::from_rgba(0.38, 0.85, 0.52, 0.55), 24.0, 42.0),
            _ => (Color::from_rgba(0.35, 0.55, 0.72, 0.55), 24.0, 40.0),
        }
    };
    let sp = to_screen(world_pos.x, world_pos.y);
    canvas.draw_rect(
        Rect2::from_components(
            sp.x - ph_w * 0.5 * scale,
            sp.y - ph_h * scale,
            ph_w * scale,
            ph_h * scale,
        ),
        ph_col,
    );
    false
}

/// Exact `KmObj::DrawLife`: `48×4` pure-black frame at `(wx - 24, overlay_top - 8)`
/// with a `48 * frac × 2` inner fill in `source_life_color` (`RGB(0,255,0)` /
/// `(255,255,0)` / `(255,0,0)`).
fn draw_source_hp_bar(
    canvas: &mut Gd<Node2D>,
    to_screen: &impl Fn(f32, f32) -> Vector2,
    wx: f32,
    overlay_top: f32,
    hp: i64,
    hp_max: i64,
    scale: f32,
) {
    if hp_max <= 0 {
        return;
    }
    let frac = (hp.max(0) as f32 / hp_max as f32).clamp(0.0, 1.0);
    let w = 48.0 * scale;
    let bg_tl = to_screen(wx - 24.0, overlay_top - 8.0);
    canvas.draw_rect(
        Rect2::from_components(bg_tl.x, bg_tl.y, w, 4.0 * scale),
        Color::BLACK,
    );
    let fill_tl = to_screen(wx - 24.0, overlay_top - 7.0);
    canvas.draw_rect(
        Rect2::from_components(fill_tl.x, fill_tl.y, w * frac, 2.0 * scale),
        source_life_color(hp, hp_max),
    );
}

/// The world point and the actor under a finger.
struct Touched<'a> {
    point: Vec2,
    entity: Option<&'a ui::Entity>,
    /// Something to fight, talk to or skin is under the finger too.
    foe_or_npc: bool,
}

/// Find what is under a finger: a stall by its overhead `vending-sign_f000.png`
/// banner, else the actor, corpse or item whose box centre is nearest. The own
/// pet is last: it must not shield the monster it is fighting.
#[allow(clippy::too_many_arguments)]
fn touch_point<'a>(
    (sx, sy): (f32, f32),
    (vp_w, vp_h): (f32, f32),
    world: &'a ui::WorldSnapshot,
    walker: &Walker,
    grid: &MapGrid,
    remote_positions: &[RemoteMotionPoint],
    render_state: &WorldRenderState,
    signs_open: bool,
) -> Touched<'a> {
    let view = map_view::view_geometry(
        vp_w,
        vp_h,
        walker.view.zoom(),
        map_view::camera_follow(walker, world),
        grid.world_w,
        grid.world_h,
    );
    let point = view.screen_to_world(vp_w, vp_h, Vec2::new(sx, sy));
    let Vec2 { x: wx, y: wy } = point;
    // A zoomed-out world draws actors smaller; the touch slop around a body
    // never drops below `MIN_ACTOR_TAP_PX` screen pixels so a finger can still
    // pick them (the HUD's own touch targets are untouched by the zoom).
    let slop = MIN_ACTOR_TAP_PX / view.scale;

    // 1. Check overhead vending stall sign hit-box first (`vending_sign_world_rect`).
    // 点击摆摊广告 off: the sign is only a picture, as on the desktop.
    for (idx, ent) in world.entities.iter().enumerate() {
        if signs_open && ent.kind == "player" && ent.on_sale {
            let pos = remote_positions
                .get(idx)
                .map(|p| Vec2::new(p.x, p.y))
                .unwrap_or_else(|| Vec2::new(ent.x as f32, ent.y as f32));
            let (x1, y1, x2, y2) = vending_sign_world_rect(
                pos,
                ent.sprite.as_ref(),
                ent.direction,
                Some("打坐"),
                !ent.guild_name.is_empty(),
            );
            if wx >= x1 - 6.0 && wx <= x2 + 6.0 && wy >= y1 - 6.0 && wy <= y2 + 6.0 {
                return Touched { point, entity: Some(ent), foe_or_npc: false };
            }
        }
    }

    // 2. Check actor body hit-box anchored on `overlay_frame_top` .. `pos.y + 16`
    let mut best_ent: Option<(&ui::Entity, (bool, f32))> = None;
    let mut foe_or_npc = false;
    for (idx, ent) in world.entities.iter().enumerate() {
        if !crate::corpse_peeling::is_selectable(ent) {
            continue;
        }
        let pos = remote_positions
            .get(idx)
            .map(|p| Vec2::new(p.x, p.y))
            .unwrap_or_else(|| Vec2::new(ent.x as f32, ent.y as f32));
        let (min, max) = actor_tap_box(ent, pos, slop, &render_state.corpse_boxes);
        if wx >= min.x && wx <= max.x && wy >= min.y && wy <= max.y {
            let use_of = crate::world_entity_interaction(world, ent);
            foe_or_npc |= matches!(use_of, Some("attack" | "talk" | "skin"));
            // A pet or summon stands in front of what it fights. It has no use of
            // its own, so anyone else under the finger comes first.
            let in_the_way = use_of.is_none() && matches!(ent.kind.as_str(), "pet" | "summon");
            let d2 = Vec2::new(wx, wy).distance_squared((min + max) * 0.5);
            if best_ent.is_none_or(|(_, best)| (in_the_way, d2) < best) {
                best_ent = Some((ent, (in_the_way, d2)));
            }
        }
    }
    Touched { point, entity: best_ent.map(|(ent, _)| ent), foe_or_npc }
}

/// A finger at `at` on the world. A tap is the desktop's left click: it
/// fights, talks, gathers, picks up, skins or opens what is there, opens a
/// vending player's stall or a person's player menu, and lets go of the target
/// on empty ground. It never walks there (movement uses the enlarged 8-way
/// directional pad). With `aim` a held key acts there instead. Returns whether
/// the hero does something now.
#[allow(clippy::too_many_arguments)]
pub fn touch(
    aim: Option<Aim>,
    at: (f32, f32),
    viewport: (f32, f32),
    world: &ui::WorldSnapshot,
    model: &mut ui::UiModel,
    walker: &mut Walker,
    grid: &MapGrid,
    remote_positions: &[RemoteMotionPoint],
    actions: &mut Actions,
    render_state: &WorldRenderState,
) -> bool {
    if world.char.name.is_empty() || world.char.dead || world.convo.is_some() {
        return false;
    }
    crate::world_click::cancel_exit(model);
    let touched = touch_point(
        at,
        viewport,
        world,
        walker,
        grid,
        remote_positions,
        render_state,
        model.system_options[ui::SystemOption::StallAdvertisement.index()],
    );
    if let Some(aim) = aim {
        let (point, entity) = (touched.point, touched.entity);
        crate::world_click::fire(aim, point, entity, world, model, walker, actions);
        return aim != Aim::Companion;
    }
    let Some(ent) = touched.entity else {
        return crate::world_click::click_ground(world, model, walker, actions);
    };
    if ent.kind == "player" && ent.on_sale {
        model.locked_target_id = Some(ent.id.clone());
        actions.push_typed(xlqy_app::ClientCommand::Vending {
            command: xlqy_core::VendingCommand::View,
            target_id: ent.id.clone(),
            slot: 0,
            unit_price: 0,
            advertisement: String::new(),
        });
        return false;
    }
    // A monster or an NPC under the same finger: the tap may have been
    // meant for it, so no menu comes up in the middle of a fight.
    if !touched.foe_or_npc {
        let at = [at.0.round() as i16, at.1.round() as i16];
        if let Some(menu) = crate::player_menu::for_tap(world, ent, at) {
            ui::reduce(model, ui::UiEvent::PlayerMenuOpened(menu));
        }
    }
    crate::world_click::click_entity(world, ent, model, walker, actions)
}

/// An actor's tap box in world pixels around its drawn feet `pos`. A living
/// actor's box runs from above its first frame top down to just under its
/// feet. A corpse lies around, below or beside its feet, so its box is the
/// visible box of the 死亡 frame it was drawn with (`KmObj::PtInObj`,
/// KmObj.cpp:395-439). Both keep the `slop` finger margin.
fn actor_tap_box(
    ent: &ui::Entity,
    pos: Vec2,
    slop: f32,
    corpse_boxes: &HashMap<String, (Vec2, Vec2)>,
) -> (Vec2, Vec2) {
    if crate::corpse_peeling::is_dead_enemy(ent) {
        if let Some((min, max)) = corpse_boxes.get(&ent.id) {
            let centre = pos + (*min + *max) * 0.5;
            let half = ((*max - *min) * 0.5).max(Vec2::splat(slop));
            return (centre - half, centre + half);
        }
    }
    // An item lies flat at its point.
    if crate::entity_interaction(ent) == Some("pickup") {
        let half = Vec2::splat(slop.max(24.0));
        return (pos - half, pos + half);
    }
    let top = overlay_frame_top(pos, ent.sprite.as_ref(), ent.direction, None);
    let half_width = 40.0_f32.max(slop);
    (
        Vec2::new(
            pos.x - half_width,
            (top - 12.0).min(pos.y - 68.0).min(pos.y - slop * 2.0),
        ),
        Vec2::new(pos.x + half_width, (pos.y + 18.0).max(pos.y + slop)),
    )
}

/// Source `GameMain.cpp:667-686`: selecting an object replaces the owner's
/// `m_Spc.m_Object`; an idle pet or summon adopts an attackable one and keeps
/// fighting it after the owner walks away (`KmNpc.cpp:1136-1146`). A tap or
/// the attack key is the phone's click, so it publishes the same object.
pub fn publish_combat_object(world: &ui::WorldSnapshot, target: &ui::Entity, actions: &mut Actions) {
    if let Some(command) = xlqy_app::companions::combat_object_command(
        false,
        xlqy_app::companions::has_living_companion(world),
        &world.char.map,
        Some(target),
    ) {
        actions.push_typed(xlqy_app::ClientCommand::Companion(command));
    }
}

#[cfg(test)]
#[path = "world_scene_tests.rs"]
mod tests;
