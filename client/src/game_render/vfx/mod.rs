use bevy::prelude::*;
use xlqy_core::{select_frame, FrameSelection, Playback, SkillPresentationKind};

use crate::{
    game_render::WorldVisualRegistry, preparation_lifecycle::CastPreparation, runtime, ui, Skills,
    Vfx,
};

pub(crate) mod click_marker;
mod craft_sound;
pub(crate) mod halo_shader;
pub(crate) mod map_presentation;
mod placement;
mod stage;
mod stage_start;
pub(crate) mod sound;

pub use click_marker::{retire_click_markers, ClickMarker};

#[cfg(test)]
pub(crate) use placement::{actor_lookup, painter_slots, EffectOwnerLayer};
#[cfg(test)]
use stage::stage_rows;
use stage::{source_anchor, stage_rows_with_direction};
pub(crate) use placement::{
    actor_lookup_with_lift, effect_placements, painter_slots_layered, EffectPlacement,
    StageGeometry,
};

fn local_spell_facing(event: &xlqy_core::SkillPresentation, local_actor_id: &str) -> Option<Vec2> {
    if event.actor_id != local_actor_id
        || !matches!(
            event.kind,
            SkillPresentationKind::Preparing | SkillPresentationKind::Released
        )
    {
        return None;
    }

    Some(crate::source_direction_vector(event.direction))
}

pub fn advance_vfx(
    timeline: Res<crate::clock::RenderTimeline>,
    mut walker: ResMut<crate::Walker>,
    skills: Res<Skills>,
    mut vfx: ResMut<Vfx>,
    mut preparation: ResMut<CastPreparation>,
    mut weather: ResMut<super::weather::WeatherLayer>,
    ui_model: Res<crate::ui::UiRes>,
    idle: Option<Res<runtime::window_idle::WindowIdle>>,
) {
    // Sounds that start while the window is minimised are skipped, not kept.
    let silent = idle.is_some_and(|idle| idle.silent());
    sound::silence_if(silent);
    let sound_enabled = !silent && ui_model.0.system_options[ui::SystemOption::Sound.index()];
    // Read only the owner identity under the lock; never copy the world.
    let (char_name, char_map, craft_start_serial) = crate::FBS_WORLD
        .lock()
        .unwrap()
        .as_ref()
        .map(|world| {
            (
                world.char.name.clone(),
                world.char.map.clone(),
                world.craft_effect_start.as_ref().map(|(serial, _)| *serial),
            )
        })
        .unwrap_or_default();
    // KmCombined::BeginItem / RealEnhanceItem play `\Sound\物件\鉴定.wav`
    // as the operation's `m_Image` effect starts.
    if craft_sound::craft_start_sounds(&mut vfx.craft_sound_serial, craft_start_serial)
        && sound_enabled
    {
        let gain = sound::source_magic_gain(0, 0);
        sound::play(
            &crate::runtime_config::asset_urls::static_asset_url(craft_sound::CRAFT_START_SOUND),
            gain,
        );
    }
    let now_ms = (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64;
    let local_actor_id = format!("entity/player/{char_name}");
    let local = map_presentation::LocalActor {
        id: &local_actor_id,
        map: &char_map,
        x: walker.pos.x.clamp(0.0, f32::from(u16::MAX)) as u16,
        y: walker.pos.y.clamp(0.0, f32::from(u16::MAX)) as u16,
        direction: xlqy_core::source_direction_from_vector(walker.facing.x, walker.facing.y),
    };
    // KmNpc::DoMagic enters 法术 on input; the server confirms or rejects.
    let cast_input = std::mem::take(&mut *runtime::inbox::CAST_PREDICTION.lock().unwrap());
    if cast_input.rejected {
        preparation.actor_animation.cancel_prediction();
    }
    if cast_input.requested && preparation.active.is_none() && walker.act.is_empty() && !walker.moving {
        preparation.actor_animation.predict_action(cast_input.action, now_ms);
    }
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
    if skills.have {
        weather.ensure_declarations(|| crate::presentation::weather_declarations(&skills.m));
    }
    weather.advance(now_ms, walker.display_camera());
    let events = std::mem::take(&mut *crate::SKILL_PRESENTATION_INBOX.lock().unwrap());
    for event in events {
        if event.map_id != char_map {
            continue;
        }
        if let Some(facing) = local_spell_facing(&event, &local_actor_id) {
            walker.facing = facing;
        }
        if event.actor_id == local_actor_id {
            if matches!(
                event.kind,
                SkillPresentationKind::Preparing | SkillPresentationKind::Released
            ) {
                super::local_swing::end_swing_for_cast(&mut walker);
            }
            match event.kind {
                SkillPresentationKind::Preparing => {
                    let skill_name = crate::FBS_WORLD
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
                    preparation.active = Some(crate::preparation_lifecycle::ActiveCastPreparation {
                        cast_id: event.cast_id.clone(),
                        skill_id: event.skill_id.clone(),
                        skill_name,
                        actor_action: "法术".into(),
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
            && matches!(event.kind, SkillPresentationKind::Preparing | SkillPresentationKind::Released)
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
            if let Some(gather_declaration) =
                crate::skill_visual_declaration(&skills, &gather.skill_id)
            {
                vfx.machine.apply_with_local_actor(
                    &gather,
                    &gather_declaration,
                    Some(&local_actor_id),
                    now_ms,
                );
            }
        }
        let Some(declaration) = crate::skill_visual_declaration(&skills, &event.skill_id) else {
            continue;
        };
        vfx.machine
            .apply_with_local_actor(&event, &declaration, Some(&local_actor_id), now_ms);
        if let Some(attached) = map_presentation::attached_effect(&event, &declaration) {
            if let Some(attached_declaration) =
                crate::skill_visual_declaration(&skills, &attached.skill_id)
            {
                vfx.machine.apply_with_local_actor(
                    &attached,
                    &attached_declaration,
                    Some(&local_actor_id),
                    now_ms,
                );
            }
        }
        vfx.applied_events.push(event);
        if vfx.applied_events.len() > 64 {
            let count = vfx.applied_events.len() - 64;
            vfx.applied_events.drain(..count);
        }
    }
    let (declarations, local_mounted) = crate::FBS_WORLD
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
                        ui::StatusEffectKind::SelfSkill | ui::StatusEffectKind::ReceivedSkill
                    )
                })
                .filter_map(|effect| crate::skill_visual_declaration(&skills, &effect.effect_id))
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
    vfx.machine.reconcile_status_effects_with_lift(
        declarations.iter(),
        &char_map,
        xlqy_core::SkillVisualPoint {
            x: walker.pos.x.clamp(0.0, f32::from(u16::MAX)) as u16,
            y: walker.pos.y.clamp(0.0, f32::from(u16::MAX)) as u16,
        },
        local_lift,
        now_ms,
    );
    vfx.machine.advance_to(now_ms);
    let sounds = vfx
        .machine
        .active()
        .iter()
        // A stage scheduled after its launch delay sounds when it starts.
        .filter(|visual| visual.started_at_ms <= now_ms)
        .filter_map(|visual| {
            let presentation = &skills.m["presentations"][&visual.skill_id];
            let sound = sound::source_stage_sound(
                visual.stage,
                presentation["move_code"]
                    .as_i64()
                    .and_then(|code| i32::try_from(code).ok())
                    .unwrap_or(-1),
                presentation["stages"]["fly"]["frames"]
                    .as_array()
                    .is_some_and(|frames| !frames.is_empty()),
                sound::StageSounds {
                    cast: presentation["sounds"]["cast"].as_str(),
                    explode: presentation["sounds"]["explode"].as_str(),
                },
            )?;
            let stage = crate::skill_stage_name(visual.stage);
            let gain = sound::source_magic_gain(
                i32::from(visual.origin.x) - walker.pos.x.round() as i32,
                i32::from(visual.origin.y) - walker.pos.y.round() as i32,
            );
            Some((
                format!("{}:{}:{stage}", visual.cast_id, visual.geometry_phase),
                sound.to_owned(),
                gain,
            ))
        })
        .collect::<Vec<_>>();
    stage_start::play_started(&mut vfx.played_sounds, sounds, sound_enabled);
}

/// Paint every visible stage at its source point, lifted by `m_Z`, with the
/// depth of its slot in the shared source painter order.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_active(
    commands: &mut Commands,
    assets: &AssetServer,
    vfx: &Vfx,
    skills: &Skills,
    camera: Vec2,
    scale: f32,
    now_ms: u64,
    placements: &[EffectPlacement],
    slots: &[usize],
    registry: &mut WorldVisualRegistry,
    mut halo_shader: Option<&mut halo_shader::VfxHaloShaderState>,
    mut halo_materials: Option<&mut Assets<halo_shader::VfxHaloMaterial>>,
) {
    for (effect, slot) in placements.iter().zip(slots) {
        let Some(visual) = vfx.machine.active().get(effect.visual) else {
            continue;
        };
        // A managed effect set draws only once every frame is loaded.
        if !super::preload::skill_effects::drawable(&visual.skill_id) {
            continue;
        }
        let stage_name = crate::skill_stage_name(visual.stage);
        let stage = &skills.m["presentations"][&visual.skill_id]["stages"][stage_name];
        let Some(frames) = stage["frames"]
            .as_array()
            .filter(|frames| !frames.is_empty())
        else {
            continue;
        };
        let frame_ms = stage["frame_ms"].as_u64().unwrap_or(120).max(1);
        let playback = match visual.playback {
            xlqy_core::SkillVisualPlayback::Once => Playback::Once,
            _ => Playback::Loop,
        };
        let geometry = crate::game_render::skill_stage_geometry(stage);
        let (direction, per_direction) = stage_rows_with_direction(
            visual,
            &geometry,
            frames.len(),
            effect.direction_dx,
            effect.direction_dy,
        );
        let FrameSelection::Active { frame, .. } = select_frame(
            now_ms.saturating_sub(visual.started_at_ms),
            per_direction,
            frame_ms,
            playback,
        ) else {
            continue;
        };
        let index = (direction * per_direction + frame).min(frames.len() - 1);
        let Some(url) = frames[index].as_str() else {
            continue;
        };
        let point = effect.placement;
        let x = (point.x as f32 - camera.x) * scale;
        let y = -((point.y - point.lift) as f32 - camera.y) * scale;
        let width = geometry.width.unwrap_or(320.0) as f32 * scale;
        let height = geometry.height.unwrap_or(240.0) as f32 * scale;
        let anchor = source_anchor(&geometry);
        let image = registry.image(assets, url.to_owned());
        let key = format!("vfx.{}.{}.{}", visual.cast_id, visual.geometry_phase, stage_name);
        if let (Some(halo), Some(mats)) = (halo_shader.as_deref_mut(), halo_materials.as_deref_mut()) {
            if halo.try_upsert_quad(mats, commands, registry, &key, image.clone(), x, y, *slot as f32 * 0.01, width, height, anchor) {
                continue;
            }
        }
        registry.upsert(commands, key.clone(), (
            Name::new(key),
            Sprite { image, custom_size: Some(Vec2::new(width, height)), ..default() },
            anchor,
            Transform::from_xyz(x, y, *slot as f32 * 0.01),
        ));
    }
}

#[cfg(test)]
mod click_marker_tests;
#[cfg(test)]
mod craft_sound_tests;
#[cfg(test)]
mod map_presentation_tests;
#[cfg(test)]
mod placement_tests;
#[cfg(test)]
mod tests;
