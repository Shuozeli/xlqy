//! Inbound map/skill presentation and status-effect reconciliation for `vfx::advance_vfx`.

use bevy::prelude::Vec2;
use xlqy_core::SkillPresentationKind;

use crate::movement_sync::{source_direction_vector, Walker};
use crate::preparation_lifecycle::{ActiveCastPreparation, CastPreparation};
use crate::runtime;

use super::{map_presentation, sound};

pub(super) fn local_spell_facing(
    event: &xlqy_core::SkillPresentation,
    local_actor_id: &str,
) -> Option<Vec2> {
    if event.actor_id != local_actor_id
        || !matches!(
            event.kind,
            SkillPresentationKind::Preparing | SkillPresentationKind::Released
        )
    {
        return None;
    }

    Some(source_direction_vector(event.direction))
}

pub(super) fn drain_map_presentations(
    local: map_presentation::LocalActor<'_>,
    weather: &mut super::super::weather::WeatherLayer,
    sound_enabled: bool,
) {
    let presentations = std::mem::take(&mut *runtime::inbox::MAP_PRESENTATION_INBOX.lock().unwrap());
    for event in presentations {
        match map_presentation::plan(event, local) {
            Some(map_presentation::MapPresentationAction::Weather(id)) => weather.queue(id),
            // An attached KmEffect takes the ordinary ActorEffect path below.
            Some(map_presentation::MapPresentationAction::AttachedEffect(effect)) => {
                runtime::inbox::SKILL_PRESENTATION_INBOX.lock().unwrap().push(effect);
            }
            Some(map_presentation::MapPresentationAction::LevelUpTip(level)) => {
                runtime::inbox::LEVEL_UP_TIP.lock().unwrap().show(level);
                if sound_enabled {
                    let url = map_presentation::LEVEL_UP_TIP_SOUND;
                    // `GpWavList->Play(..., 0, 0)`: centred at the source 0 dB gain.
                    let gain = sound::source_magic_gain(0, 0);
                    sound::play(&crate::runtime_config::asset_urls::static_asset_url(url), gain);
                }
            }
            None => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn drain_skill_presentations(
    char_map: &str,
    local_actor_id: &str,
    now_ms: u64,
    walker: &mut Walker,
    preparation: &mut CastPreparation,
    machine: &mut xlqy_core::SkillVfxMachine,
    applied_events: &mut Vec<xlqy_core::SkillPresentation>,
    mut declaration_of: impl FnMut(&str) -> Option<xlqy_core::SkillVisualDeclaration>,
) {
    let events = std::mem::take(&mut *runtime::inbox::SKILL_PRESENTATION_INBOX.lock().unwrap());
    for event in events {
        if event.map_id != char_map {
            continue;
        }
        if let Some(facing) = local_spell_facing(&event, local_actor_id) {
            walker.facing = facing;
        }
        if event.actor_id == local_actor_id {
            if matches!(
                event.kind,
                SkillPresentationKind::Preparing | SkillPresentationKind::Released
            ) {
                super::super::local_swing::end_swing_for_cast(walker);
            }
            match event.kind {
                SkillPresentationKind::Preparing => {
                    let skill_name = runtime::inbox::FBS_WORLD
                        .lock()
                        .unwrap()
                        .as_ref()
                        .and_then(|world| {
                            world
                                .skill_defs
                                .iter()
                                .find(|skill| skill.skill_id == event.skill_id)
                                .map(|skill| skill.name.clone())
                        })
                        .unwrap_or_else(|| event.skill_id.clone());
                    preparation.active = Some(ActiveCastPreparation {
                        cast_id: event.cast_id.clone(),
                        skill_id: event.skill_id.clone(),
                        skill_name,
                        actor_action: super::CAST_ACTION.into(),
                        started_at_ms: now_ms,
                        duration_ms: event.duration_ms,
                    });
                    let ultimate = crate::player::warrior_ultimate_action(&event.skill_id);
                    preparation.actor_animation.prepare_action(&event.cast_id, ultimate, now_ms);
                }
                SkillPresentationKind::Released => {
                    preparation.active = None;
                    let ultimate = crate::player::warrior_ultimate_action(&event.skill_id);
                    preparation.actor_animation.release_action(&event.cast_id, ultimate, now_ms);
                }
                SkillPresentationKind::Cancelled => {
                    // A server cancellation retires only the bar it owns: an
                    // interrupted item preparation must not hide the skill
                    // bar whose acceptance interrupted it.
                    if preparation.active.as_ref().is_some_and(|active| {
                        active.cast_id == event.cast_id
                            || crate::item_preparation::owns_cancellation(
                                &active.cast_id,
                                &event.cast_id,
                            )
                    }) {
                        preparation.active = None;
                    }
                    preparation.actor_animation.cancel(&event.cast_id);
                }
                _ => {}
            }
        } else if event.actor_id.starts_with("entity/player/")
            && matches!(
                event.kind,
                SkillPresentationKind::Preparing | SkillPresentationKind::Released
            )
        {
            if let Some(action) = crate::player::warrior_ultimate_action(&event.skill_id) {
                runtime::inbox::REMOTE_CAST_ACTION_INBOX.lock().unwrap().push(
                    runtime::inbox::RemoteCastAction {
                        actor_id: event.actor_id.clone(),
                        cast_id: event.cast_id.clone(),
                        action,
                    },
                );
            }
        }
        if let Some(gather) = map_presentation::cast_gather_effect(&event) {
            if let Some(gather_declaration) = declaration_of(&gather.skill_id) {
                machine.apply_with_local_actor(
                    &gather,
                    &gather_declaration,
                    Some(local_actor_id),
                    now_ms,
                );
            }
        }
        let Some(declaration) = declaration_of(&event.skill_id) else {
            continue;
        };
        machine.apply_with_local_actor(&event, &declaration, Some(local_actor_id), now_ms);
        if let Some(attached) = map_presentation::attached_effect(&event, &declaration) {
            if let Some(attached_declaration) = declaration_of(&attached.skill_id) {
                machine.apply_with_local_actor(
                    &attached,
                    &attached_declaration,
                    Some(local_actor_id),
                    now_ms,
                );
            }
        }
        applied_events.push(event);
        if applied_events.len() > 64 {
            let count = applied_events.len() - 64;
            applied_events.drain(..count);
        }
    }
}

pub(super) fn reconcile_status_effects(
    char_map: &str,
    now_ms: u64,
    walker: &Walker,
    machine: &mut xlqy_core::SkillVfxMachine,
    mut declaration_of: impl FnMut(&str) -> Option<xlqy_core::SkillVisualDeclaration>,
) {
    let (declarations, local_mounted) = runtime::inbox::FBS_WORLD
        .lock()
        .unwrap()
        .as_ref()
        .map(|world| {
            let declarations = world
                .status_effects
                .iter()
                .filter(|effect| {
                    matches!(
                        effect.kind,
                        crate::ui::StatusEffectKind::SelfSkill
                            | crate::ui::StatusEffectKind::ReceivedSkill
                    )
                })
                .filter_map(|effect| declaration_of(&effect.effect_id))
                .collect::<Vec<_>>();
            let mounted = world.char.mount
                || world.char.sprite.as_ref().is_some_and(|sprite| {
                    sprite.frame_base.trim_start_matches('/').starts_with("mount/")
                });
            (declarations, mounted)
        })
        .unwrap_or_default();
    let local_lift = walker
        .jump
        .map_or(if local_mounted { 60 } else { 0 }, |jump| jump.flight.z());
    machine.reconcile_status_effects_with_lift(
        declarations.iter(),
        char_map,
        xlqy_core::SkillVisualPoint {
            x: walker.pos.x.clamp(0.0, f32::from(u16::MAX)) as u16,
            y: walker.pos.y.clamp(0.0, f32::from(u16::MAX)) as u16,
        },
        local_lift,
        now_ms,
    );
}
