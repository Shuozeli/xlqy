use bevy::prelude::*;
use xlqy_core::{select_frame, FrameSelection, Playback};

use crate::{
    game_render::WorldVisualRegistry, preparation_lifecycle::CastPreparation, runtime, ui, Skills,
    Vfx,
};

mod apply;
pub(crate) mod click_marker;
mod craft_sound;
pub(crate) mod halo_shader;
pub(crate) mod map_presentation;
mod placement;
mod stage;
mod stage_start;
pub(crate) mod sound;

pub use click_marker::{retire_click_markers, ClickMarker};

pub(super) const CAST_ACTION: &str = "法术";

#[cfg(test)]
use apply::local_spell_facing;
#[cfg(test)]
pub(crate) use placement::{actor_lookup, painter_slots, EffectOwnerLayer};
#[cfg(test)]
use stage::stage_rows;
use stage::{source_anchor, stage_rows_with_direction};
pub(crate) use placement::{
    actor_lookup_with_lift, effect_placements, painter_slots_layered, EffectPlacement,
    StageGeometry,
};

pub fn advance_vfx(
    timeline: Res<crate::clock::RenderTimeline>,
    mut walker: ResMut<crate::movement_sync::Walker>,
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
    let (char_name, char_map, craft_start_serial) = runtime::inbox::FBS_WORLD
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
    apply::drain_map_presentations(local, &mut weather, sound_enabled);
    if skills.have {
        weather.ensure_declarations(|| crate::presentation::weather_declarations(&skills.m));
    }
    weather.advance(now_ms, walker.display_camera());
    let Vfx { machine, applied_events, .. } = &mut *vfx;
    apply::drain_skill_presentations(
        &char_map,
        &local_actor_id,
        now_ms,
        &mut walker,
        &mut preparation,
        machine,
        applied_events,
        |skill_id| crate::skill_visual_declaration(&skills, skill_id),
    );
    apply::reconcile_status_effects(&char_map, now_ms, &walker, machine, |skill_id| {
        crate::skill_visual_declaration(&skills, skill_id)
    });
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
