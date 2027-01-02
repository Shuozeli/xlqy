//! What happened since the last frame: hits, effects, sounds.

use crate::world_scene::warrior_ultimate_action;
use std::collections::HashSet;

use glam::Vec2;
use xlqy_core::{RemoteMotionPoint, SkillPresentationKind, SkillVisualPoint, StatusEffectKind};

use super::{actor::held_pose_stays, state::WorldRenderState, swing::end_swing_for_cast};
use crate::{
    map_view::{self},
    ui,
    world_overlays::{
        attached_effect, cast_gather_effect, local_action, overlay_frame_top,
        plan_map_presentation, skill_stage_name, skill_visual_declaration, HurtOwner,
        LocalPoseInput, MapPresentationPlan, ABOVE_FRAME_TOP,
    },
    ActiveCastPreparation, CastPreparation, Walker,
};

const LEVEL_UP_TIP_SOUND: &str = "assets/ui/trade/invitation.wav";

impl WorldRenderState {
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
                        crate::runtime::inbox::LEVEL_UP_TIP
                            .lock()
                            .unwrap()
                            .show(level);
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

            if let Some(manifest) = self.skill_art.as_ref() {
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
        if let Some(manifest) = self.skill_art.as_ref() {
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
        if let Some(manifest) = self.skill_art.as_ref() {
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
                let sound = manifest
                    .skill(&visual.skill_id)
                    .and_then(|art| art.stage_sound(visual.stage));
                if let Some(sound) = sound {
                    let gain = crate::audio::source_magic_gain(
                        i32::from(visual.origin.x) - hx_i,
                        i32::from(visual.origin.y) - hy_i,
                    );
                    crate::audio::enqueue_sfx(sound, gain);
                }
            }
        }
        self.played_vfx_sounds
            .retain(|k| live_sound_keys.contains(k));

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
        for crit_id in crate::runtime::inbox::take_critical_hits() {
            self.hurt_state.mark_critical(&crit_id);
        }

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
        let local_draw_pos = walker.jump.as_ref().map_or(hero_pos, |j| {
            Vec2::new(hero_pos.x, hero_pos.y - j.flight.z() as f32)
        });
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
            let (dir, _, st) = remote_poses.get(idx).copied().unwrap_or((
                ent.direction,
                ent.appearance_action,
                ent.state,
            ));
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
}
