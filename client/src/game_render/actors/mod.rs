use bevy::{prelude::*, sprite::Anchor};
pub(crate) mod attack_prefetch;
pub(crate) mod chat_bubble;
mod cloth_effect;
pub(crate) mod corpse_fade;
mod delivery_policy;
#[cfg(test)]
mod gather_prefetch;
pub(crate) mod idle_prefetch;
mod life_number;
mod name_label;
#[cfg(test)]
mod actor_tracking_tests;
#[cfg(test)]
mod mount_overlay_tests;
pub(crate) mod local_death;
mod local_prefetch;
pub(crate) mod locomotion_prefetch;
#[cfg(test)]
mod mine_prefetch;
pub(crate) mod pose_clock;
pub(crate) mod remote_action;
mod remote_prefetch;
#[cfg(test)]
mod sit_prefetch;
pub(crate) mod jump_prefetch;
pub(crate) mod spell_prefetch;
mod summon_prefetch;
mod task_mark;
mod vending_sign;
pub use vending_sign::{has_overhead_badge as vending_sign_has_badge, vending_sign_world_rect};
use vending_sign::spawn_vending_sign;
pub(super) use remote_action::select as remote_entity_action;
use super::hurt_numbers::Owner;
use name_label::{entity_label, name_color, player_color};
use xlqy_core::RemoteMotionPoint;

use crate::{
    game_render::{
        sprite::{frame_geometry, frame_url, frame_url_with_override, sheet_frame_with_override},
        WorldVisualRegistry,
    },
    preparation_lifecycle::CastPreparation, ui, ActorOverlayDebug, Combat, Walker,
};

/// `KmMpc::DrawMenpai` (`blade2/src/KmMpc.cpp:140`) paints one label above the
/// actor: `sprintf(Buf, "%s[%s]", m_Menpai, m_Title)`. It returns before
/// painting when `m_Menpai[0] == 0`, so a player with no guild shows nothing at
/// all, while a guilded player with no 称号 still shows `帮派名[]`.
///
/// The original stores the guild name in a field named `m_Menpai`
/// (`GameMain.cpp:3513` uses it as the guild-list key). We keep 门派 and 帮派
/// apart, so this label reads the guild fields and never `Entity::school`.
pub(crate) fn guild_label(guild_name: &str, guild_title: &str) -> Option<String> {
    (!guild_name.is_empty()).then(|| format!("{guild_name}[{guild_title}]"))
}

/// The overhead name text `spawn_actor` paints for a remote actor
/// (`KmObj::DrawName`), for the render report.
pub(crate) fn name_label_text(entity: &ui::Entity) -> Option<String> {
    entity_label(entity)
}

/// The hero's overhead name text, with the PK suffix (`KmObj::DrawName`).
pub(crate) fn local_name_label_text(name: &str, pk_mode: u8) -> String {
    name_label::player_label(name, i64::from(pk_mode))
}

pub(crate) fn guild_visual_key(id: &str) -> String {
    format!("actor.{id}.guild")
}

/// XLQY 3.0 Title System overhead label (`【称号名】`), hidden when blank.
#[cfg(test)]
pub(crate) fn title_label(active_title: &str) -> Option<String> {
    let trimmed = active_title.trim();
    (!trimmed.is_empty()).then(|| format!("【{trimmed}】"))
}

/// XLQY 3.0 Title System overhead color mapped cleanly by tier (`0` 凡 .. `4` 神).
#[cfg(test)]
pub(crate) fn title_tier_color(tier: u8) -> Color {
    match tier {
        0 => Color::srgb_u8(242, 240, 234), // 凡：素白
        1 => Color::srgb_u8(94, 226, 138),  // 法：翠绿
        2 => Color::srgb_u8(92, 186, 255),  // 宝：天蓝
        3 => Color::srgb_u8(204, 134, 255), // 仙：紫霄
        _ => Color::srgb_u8(255, 206, 86),  // 神：御金
    }
}

#[cfg(test)]
pub(crate) fn title_visual_key(id: &str) -> String {
    format!("actor.{id}.title")
}

fn first_frame_offset_y(
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: Option<&str>,
) -> f32 {
    let Some(descriptor) = descriptor else {
        return 0.0;
    };
    let direction = direction.rem_euclid(frame_geometry(descriptor, action).dirs.max(1)) as usize;
    action
        .and_then(|name| descriptor.actions.iter().find(|entry| entry.name == name))
        .and_then(|entry| entry.first_frame_offset_y_by_direction.get(direction))
        .or_else(|| descriptor.first_frame_offset_y_by_direction.get(direction))
        .copied()
        .unwrap_or_default()
}

pub fn overlay_frame_top(
    world_position: Vec2,
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: Option<&str>,
) -> f32 {
    let actor_center_y = descriptor.map_or(80.0, |sprite| frame_geometry(sprite, action).cy);
    world_position.y - actor_center_y + first_frame_offset_y(descriptor, direction, action)
}

fn source_screen_position(world: Vec2, camera: Vec2, scale: f32) -> Vec2 {
    Vec2::new((world.x - camera.x) * scale, -(world.y - camera.y) * scale)
}

fn source_life_color(current: i64, maximum: i64) -> Color {
    if current > maximum * 2 / 3 {
        Color::srgb_u8(0, 255, 0)
    } else if current < maximum / 3 {
        Color::srgb_u8(255, 0, 0)
    } else {
        Color::srgb_u8(255, 255, 0)
    }
}

fn actor_display_identity(descriptor: &ui::Sprite) -> String {
    // Action atlases have different frame-base hashes and frame sizes (`fw`/`fh`)
    // even though they are alternate poses of the same source body (e.g. 站立
    // vs 跑步). Keep only the stable parent source and equipment in the identity
    // so a cold run/turn frame keeps the last loaded pose visible — paired with
    // that pose's own FrameGeometry stored in FrameFallback — instead of
    // flashing blank or showing the loading placeholder during movement.
    format!("{}|{}", descriptor.frame_base, descriptor.extra)
}

fn actor_clip_frame_urls(
    descriptor: &ui::Sprite,
    direction: i64,
    action: Option<&str>,
) -> Vec<String> {
    let frames = action
        .and_then(|name| descriptor.actions.iter().find(|clip| clip.name == name))
        .map_or(descriptor.frames, |clip| clip.frames)
        .max(1) as usize;
    (0..frames)
        .filter_map(|frame| {
            frame_url_with_override(descriptor, direction, action, 0.0, Some(frame))
        })
        .collect()
}

/// Grounded placeholder silhouette drawn while an actor's sprite image is
/// still streaming in (or missing), ensuring players/NPCs remain immediately
/// visible and interactive on non-blocking web loads.
fn loading_placeholder_style(id: &str, actor_kind: &str) -> (Color, Vec2) {
    if id == "player.local" {
        return (Color::srgba(0.92, 0.78, 0.35, 0.65), Vec2::new(26.0, 44.0));
    }
    match actor_kind {
        "player" => (Color::srgba(0.45, 0.80, 0.95, 0.55), Vec2::new(26.0, 44.0)),
        "enemy" | "corpse" => (Color::srgba(0.88, 0.32, 0.30, 0.55), Vec2::new(28.0, 40.0)),
        "npc" => (Color::srgba(0.38, 0.85, 0.52, 0.55), Vec2::new(24.0, 42.0)),
        "item" | "floor_item" => (Color::srgba(0.95, 0.78, 0.35, 0.60), Vec2::new(18.0, 18.0)),
        _ => (Color::srgba(0.65, 0.70, 0.72, 0.50), Vec2::new(24.0, 36.0)),
    }
}

fn spawn_actor(
    commands: &mut Commands,
    assets: &AssetServer,
    id: &str,
    name: &str,
    actor_kind: &str,
    direct_icon: Option<&str>,
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: Option<&str>,
    world_position: Vec2,
    camera: Vec2,
    scale: f32,
    seconds: f64,
    frame_override: Option<usize>,
    depth: f32,
    color: Color,
    hp: Option<(i64, i64)>,
    show_life_numbers: bool,
    show_name: bool,
    school: &str,
    guild_title: &str,
    show_school: bool,
    active_title: &str,
    active_title_tier: u8,
    projected_state: Option<i64>,
    registry: &mut WorldVisualRegistry,
    font: &Handle<Font>,
) {
    let base = Vec2::new(
        (world_position.x - camera.x) * scale,
        -(world_position.y - camera.y) * scale,
    );
    let z = depth;
    let visual_key = format!("actor.{id}.sprite");
    let intent = |requested_url| super::actor_frame_intent::ActorFrameIntent {
        state: projected_state,
        direction,
        action: action.unwrap_or("站立").into(),
        requested_url,
        world_position: [world_position.x, world_position.y],
    };
    if let Some(icon) = direct_icon.filter(|icon| !icon.is_empty()) {
        let url = crate::asset_url(icon);
        let image = registry.displayed_image(assets, &visual_key, url.clone());
        if !matches!(
            assets.load_state(image.id()),
            bevy::asset::LoadState::Loaded
        ) {
            let (placeholder_color, size) = loading_placeholder_style(id, actor_kind);
            registry.upsert(
                commands,
                format!("actor.{id}.loading_placeholder"),
                (
                    Sprite::from_color(placeholder_color, size * scale),
                    Anchor::BOTTOM_CENTER,
                    Transform::from_xyz(base.x, base.y, z - 0.05),
                ),
            );
        }
        registry.upsert(
            commands,
            visual_key,
            (
                Name::new(id.to_owned()),
                intent(Some(url)),
                Sprite {
                    image,
                    custom_size: Some(Vec2::splat(32.0 * scale)),
                    ..default()
                },
                Anchor::BOTTOM_CENTER,
                Transform::from_xyz(base.x, base.y, z),
            ),
        );
    } else if let Some((descriptor, url)) = descriptor.and_then(|descriptor| {
        let url = if frame_override.is_some() {
            frame_url_with_override(descriptor, direction, action, seconds, frame_override)
        } else {
            frame_url(descriptor, direction, action, seconds)
        };
        url.map(|url| (descriptor, url))
    }) {
        let geometry = frame_geometry(descriptor, action);
        let frame_intent = intent(Some(url.clone()));
        let requested_frame = frame_override.unwrap_or_else(|| {
            let (frames, frame_ms) = pose_clock::clip_timing(descriptor, action.unwrap_or("站立"));
            pose_clock::loop_frame((seconds * 1_000.0).max(0.0) as u64, frames, frame_ms)
        });
        let compatible_urls = pose_clock::recent_first(
            actor_clip_frame_urls(descriptor, direction, action),
            requested_frame,
        );
        let sheet_frame = delivery_policy::uses_full_atlas(actor_kind)
            .then(|| {
                sheet_frame_with_override(descriptor, direction, action, seconds, frame_override)
            })
            .flatten();
        // A living RUN/attack texture is not a valid fallback for a corpse.
        // Death is warmed before the transition and its clock waits for all
        // frames; if loading fails, expose the requested death image as such.
        let (image, rect, displayed_geometry) = if local_death::is_local_death(id, action) {
            (registry.image(assets, url), None, geometry)
        } else {
            let image_url = sheet_frame
                .as_ref()
                .map(|frame| frame.url.clone())
                .unwrap_or(url);
            registry.displayed_actor_image(
                assets,
                &visual_key,
                actor_display_identity(descriptor),
                image_url,
                sheet_frame.as_ref().map(|frame| frame.rect),
                geometry,
                &compatible_urls,
            )
        };
        if !matches!(
            assets.load_state(image.id()),
            bevy::asset::LoadState::Loaded
        ) {
            let (placeholder_color, size) = loading_placeholder_style(id, actor_kind);
            registry.upsert(
                commands,
                format!("actor.{id}.loading_placeholder"),
                (
                    Sprite::from_color(placeholder_color, size * scale),
                    Anchor::BOTTOM_CENTER,
                    Transform::from_xyz(base.x, base.y, z - 0.05),
                ),
            );
        }
        registry.upsert(
            commands,
            visual_key,
            (
                Name::new(id.to_owned()),
                frame_intent,
                Sprite {
                    image,
                    custom_size: Some(
                        Vec2::new(displayed_geometry.fw, displayed_geometry.fh) * scale,
                    ),
                    rect,
                    ..default()
                },
                Anchor(Vec2::new(
                    displayed_geometry.cx / displayed_geometry.fw - 0.5,
                    0.5 - displayed_geometry.cy / displayed_geometry.fh,
                )),
                Transform::from_xyz(base.x, base.y, z),
            ),
        );
    } else {
        registry.upsert(
            commands,
            visual_key,
            (
                Name::new(id.to_owned()),
                intent(None),
                Sprite::from_color(color, Vec2::splat(18.0 * scale)),
                Transform::from_xyz(base.x, base.y + 9.0 * scale, z),
            ),
        );
    }
    cloth_effect::draw(commands, assets, registry, id, descriptor, action, seconds, base, scale, z);
    let overlay_top = overlay_frame_top(world_position, descriptor, direction, action);
    if show_name {
        let screen = source_screen_position(
            Vec2::new(world_position.x, overlay_top - 20.0 + 6.0),
            camera,
            scale,
        );
        registry.upsert_text2d(
            commands,
            format!("actor.{id}.name"),
            crate::game_ui::theme::display_text(name),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(12.0 * scale),
                ..default()
            },
            TextColor(color),
            Transform::from_xyz(screen.x, screen.y, z + 10.0),
        );
    }
    let painted_guild = show_school
        .then(|| guild_label(school, guild_title))
        .flatten();
    if let Some(label) = painted_guild.as_deref() {
        let screen = source_screen_position(
            Vec2::new(world_position.x, overlay_top - 32.0 + 6.0),
            camera,
            scale,
        );
        registry.upsert_text2d(
            commands,
            guild_visual_key(id),
            crate::game_ui::theme::display_text(label),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(12.0 * scale),
                ..default()
            },
            TextColor(Color::srgb_u8(0, 219, 255)),
            Transform::from_xyz(screen.x, screen.y, z + 11.0),
        );
    }
    if let Some(trimmed) = show_school.then(|| active_title.trim()).filter(|s| !s.is_empty()) {
        let title_y = if painted_guild.is_some() { overlay_top - 49.0 } else { overlay_top - 38.0 };
        registry.overhead_titles.push(crate::screen_ui::title_vfx::OverheadTitleAnchor {
            actor_id: id.to_string(),
            title: trimmed.to_string(),
            tier: active_title_tier,
            head_logical: [400.0 + world_position.x - camera.x, 300.0 + title_y - camera.y],
            foot_logical: [400.0 + world_position.x - camera.x, 300.0 + world_position.y - camera.y],
            is_local: id == "player.local",
            on_sale: false,
        });
    }
    if let Some((current, maximum)) = hp.filter(|(_, maximum)| *maximum > 0) {
        let width = 48.0 * scale;
        let fraction = (current as f32 / maximum as f32).clamp(0.0, 1.0);
        let top_left = source_screen_position(
            Vec2::new(world_position.x - 24.0, overlay_top - 8.0),
            camera,
            scale,
        );
        let life_color = source_life_color(current, maximum);
        registry.upsert(
            commands,
            format!("actor.{id}.hp.background"),
            (
                Sprite::from_color(Color::BLACK, Vec2::new(width, 4.0 * scale)),
                Transform::from_xyz(top_left.x + width * 0.5, top_left.y - 2.0 * scale, z + 8.0),
            ),
        );
        registry.upsert(
            commands,
            format!("actor.{id}.hp.value"),
            (
                Sprite::from_color(life_color, Vec2::new(width * fraction, 2.0 * scale)),
                Transform::from_xyz(
                    top_left.x + width * fraction * 0.5,
                    top_left.y - 2.0 * scale,
                    z + 9.0,
                ),
            ),
        );
        if let Some(text) = life_number::text(show_life_numbers, current, maximum) {
            registry.upsert_text2d(
                commands,
                format!("actor.{id}.hp.number"),
                crate::game_ui::theme::display_text(text),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(12.0 * scale),
                    ..default()
                },
                TextColor(life_color),
                Transform::from_xyz(
                    top_left.x + width * 0.5,
                    top_left.y - 10.0 * scale,
                    z + 10.0,
                ),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn(
    commands: &mut Commands,
    assets: &AssetServer,
    world: &ui::WorldSnapshot,
    walker: &Walker,
    positions: &[RemoteMotionPoint],
    entity_lifts: &[i32],
    hovered_entity: Option<&str>,
    scale: f32,
    seconds: f64,
    now_ms: u64,
    preparation: &mut CastPreparation,
    entity_depths: &[f32],
    portal_depths: &[f32],
    player_depth: f32,
    overlay_debug: &ActorOverlayDebug,
    combat: &mut Combat,
    system_options: &[bool; 26],
    show_life_numbers: bool,
    vending_sign_hover: &super::input::VendingSignHover,
    registry: &mut WorldVisualRegistry,
    font: &Handle<Font>,
) {
    registry.overhead_titles.clear();
    registry.overhead_chat.observe(&world.chat_log, seconds);
    let show_overhead_chat = system_options[ui::SystemOption::OverheadChat.index()];
    let direction = crate::movement_sync::render_direction(walker.facing);
    let preparation_frame =
        super::preparation_actor_frame(world.char.sprite.as_ref(), preparation, now_ms);
    let mounted = world.char.mount && world.char.mount_sprite.is_some();
    let player_descriptor = if mounted {
        world.char.mount_sprite.as_ref()
    } else {
        world.char.sprite.as_ref()
    };
    let (action, pose_source) = pose_clock::local_action(pose_clock::LocalPoseInput {
        dead: world.char.dead,
        on_sale: world.on_sale,
        mounted,
        moving: walker.moving,
        preparation_action: preparation_frame
            .as_ref()
            .map(|frame| frame.action_name.as_str()),
        act: &walker.act,
    });
    // Keep bounded active-direction preparation separate from the rolling
    // world cache. Defer speculative multi-clip/death prewarming until the
    // visible map ground & scene sprites have settled.
    let viewport_map_ready = crate::game_render::map::is_viewport_map_ready();
    if viewport_map_ready {
        registry.prepare_local_images(
            assets,
            local_prefetch::frame_urls(&world.char, direction, action),
        );
    }
    let death_urls = if world.char.dead || viewport_map_ready {
        player_descriptor
            .map(|descriptor| local_death::frame_urls(descriptor, Some(direction)))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let death_ready = !death_urls.is_empty()
        && death_urls.into_iter().all(|url| {
            let image = registry.image(assets, url);
            matches!(
                assets.load_state(image.id()),
                bevy::asset::LoadState::Loaded
            )
        });
    let death_phase =
        registry
            .local_death
            .phase_ms(&world.char.name, world.char.dead, death_ready, now_ms);
    let action_frame = if let Some(phase_ms) = death_phase {
        // Death owns frame selection, even if a stale attack/cast is pending.
        Some(
            super::source_actor_action_frame_held(player_descriptor, "死亡", phase_ms).unwrap_or(0),
        )
    } else {
        match pose_source {
            pose_clock::PoseSource::Preparation => {
                preparation_frame.as_ref().map(|frame| frame.frame)
            }
            pose_clock::PoseSource::Act => {
                super::active_actor_action_frame(player_descriptor, walker, seconds)
            }
            pose_clock::PoseSource::Locomotion => player_descriptor.map(|descriptor| {
                registry
                    .pose_clock
                    .frame("player.local", descriptor, action, now_ms)
            }),
            pose_clock::PoseSource::Death | pose_clock::PoseSource::Sale => None,
        }
    };
    if walker.moving {
        if let Some((descriptor, action_descriptor)) = player_descriptor.and_then(|descriptor| {
            descriptor
                .actions
                .iter()
                .find(|candidate| candidate.name == action)
                .map(|action_descriptor| (descriptor, action_descriptor))
        }) {
            for frame in 0..action_descriptor.frames.max(1) as usize {
                if let Some(url) = frame_url_with_override(
                    descriptor,
                    direction,
                    Some(action),
                    seconds,
                    Some(frame),
                ) {
                    registry.image(assets, url);
                }
            }
        }
    }
    let (render_pos, render_camera) = (walker.display_pos(), walker.display_camera());
    let player_draw_pos = walker.jump.as_ref().map_or(render_pos, |_| crate::movement_sync::jump_draw_position(walker));
    let (local_show_life, local_show_guild) = actor_overlay_visibility(
        world.char.dead,
        "player",
        system_options[ui::SystemOption::CharacterLife.index()],
        system_options[ui::SystemOption::GuildTitle.index()],
    );
    spawn_actor(
        commands,
        assets,
        "player.local",
        &name_label::player_label(&world.char.name, i64::from(world.char.pk_mode)),
        "player",
        None,
        player_descriptor,
        direction,
        Some(action),
        player_draw_pos,
        render_camera,
        scale,
        seconds,
        action_frame,
        player_depth,
        player_color(world.char.asc_class, world.char.honor),
        local_show_life.then_some((
            overlay_debug.life(None, world.char.life[0], world.char.life[1]),
            world.char.life[1],
        )),
        show_life_numbers,
        system_options[ui::SystemOption::CharacterName.index()],
        &world.char.guild_name,
        &world.char.guild_title,
        local_show_guild,
        &world.char.active_title,
        world.char.active_title_tier,
        None,
        registry,
        font,
    );
    let local_stealth_alpha = if walker.control.hidden() || world.control.hide_seconds > 0 {
        16u8
    } else {
        0u8
    };
    if local_stealth_alpha > 0 {
        let opacity = f32::from(local_stealth_alpha) / 32.0;
        corpse_fade::apply(
            commands,
            registry.entities.get("actor.player.local.sprite").copied(),
            opacity,
        );
        corpse_fade::apply(
            commands,
            registry
                .entities
                .get("actor.player.local.cloth_effect")
                .copied(),
            opacity,
        );
    }
    if mounted || walker.jump.is_some() {
        spawn_ground_shadow(
            commands,
            "player.local",
            render_pos,
            render_camera,
            scale,
            player_depth,
            registry,
        );
    }
    if show_overhead_chat {
        if let Some(bubble) = registry
            .overhead_chat
            .active_text(&world.char.name, seconds)
            .map(str::to_owned)
        {
            let overlay_top =
                overlay_frame_top(player_draw_pos, player_descriptor, direction, Some(action));
            chat_bubble::draw(
                commands,
                "player.local",
                &bubble,
                player_draw_pos.x,
                overlay_top,
                local_show_guild && guild_label(&world.char.guild_name, &world.char.guild_title).is_some(),
                world.on_sale,
                render_camera,
                scale,
                player_depth,
                registry,
                font,
            );
        }
    }
    if world.on_sale {
        if let Some(a) = registry.overhead_titles.iter_mut().find(|a| a.actor_id == "player.local") {
            a.on_sale = true;
            a.head_logical[1] -= 34.0;
        }
        spawn_vending_sign(
            commands,
            assets,
            "player.local",
            &world.sale_ad,
            world.char.sprite.as_ref(),
            direction,
            Some("打坐"),
            vending_sign::has_overhead_badge(
                &world.char.guild_name,
                "",
                &world.char.active_title,
            ),
            render_pos,
            render_camera,
            scale,
            player_depth,
            false,
            registry,
            font,
        );
    }
    // 画面缩放: prewarm every actor the zoomed view shows once the visible map is ready.
    if viewport_map_ready && registry.should_advance_remote_prefetch() {
        let origin = remote_prefetch::ViewOrigin::around(render_camera, walker.view);
        registry.prepare_remote_sheets(assets, remote_prefetch::sheet_urls(&world.entities, origin));
        registry.prepare_remote_images(
            assets,
            remote_prefetch::frame_urls(
                &world.entities,
                origin,
                &summon_prefetch::bound_visuals(world),
                seconds,
            ),
        );
    }
    let cull_far_actors =
        crate::runtime_config::is_mobile_hud() && !crate::runtime::inbox::render_report_requested();
    let zoom_inv = 1.0 / walker.view.zoom().max(0.25);
    let cull_rx = 960.0 * zoom_inv;
    let cull_ry = 720.0 * zoom_inv;
    let local_actor_id = format!("entity/player/{}", world.char.name);
    let viewer_find_hide = walker.control.finding_hidden() || world.control.find_hide_seconds > 0;
    let npc_deaths = crate::runtime::inbox::take_npc_deaths();
    remote_action::apply_outcomes(&mut registry.one_shot_clips, &local_actor_id, &world.entities, now_ms);
    registry.forget_absent_actors(&world.entities);
    for (index, (entity, position)) in world.entities.iter().zip(positions).enumerate() {
        if entity.kind == "player" && system_options[ui::SystemOption::HideNearbyPlayers.index()] {
            continue;
        }
        // Track every authoritative state, including the live state. Debug
        // fixtures and ordinary respawns may reuse an entity id; if only the
        // corpse state is observed here, a later death with that id inherits
        // the previous corpse's finished animation phase.
        let state_phase_ms = registry.actor_state_phase_ms(&entity.id, entity.state, now_ms);
        let presentation = registry.corpse_fade.observe(
            &entity.id,
            entity.state,
            entity.sprite.as_ref().is_some_and(|sprite| sprite.corpse_fades),
            now_ms,
        );
        if presentation == corpse_fade::Presentation::Removed {
            continue;
        }
        let (entity_action, action_frame) =
            remote_action::pose(entity, state_phase_ms, &mut registry.one_shot_clips, now_ms);
        if cull_far_actors
            && ((position.x - render_camera.x).abs() > cull_rx
                || (position.y - render_camera.y).abs() > cull_ry)
        {
            if matches!(
                entity.kind.as_str(),
                "enemy" | "corpse" | "npc" | "player" | "pet" | "summon"
            ) {
                let top = overlay_frame_top(
                    Vec2::new(position.x, position.y),
                    entity.sprite.as_ref(),
                    entity.direction,
                    entity_action,
                );
                let dead = entity.state == 8 || entity.kind == "corpse";
                combat.0.observe_life(
                    &entity.id,
                    if dead { 0 } else { entity.hp },
                    if entity.kind == "enemy" || entity.kind == "corpse" {
                        Owner::Monster
                    } else {
                        Owner::Actor
                    },
                    Vec2::new(position.x, top - super::hurt_numbers::ABOVE_FRAME_TOP),
                    npc_deaths.get(&entity.id).copied(),
                );
            }
            continue;
        }
        // Warm the finite death action only for actor classes that can enter
        // the authoritative death lifecycle. Passive NPCs stream their idle
        // frames and must not fill the browser cache with unused death images.
        // The playback path stays three frames ahead if a combat actor first
        // becomes visible after already dying.
        if let Some((descriptor, death_action)) =
            delivery_policy::prewarms_death_frames(&entity.kind)
                .then(|| entity.sprite.as_ref())
                .flatten()
                .and_then(|descriptor| {
                    descriptor
                        .actions
                        .iter()
                        .find(|action| action.name == "死亡")
                        .map(|action| (descriptor, action))
                })
        {
            let (preload_start, preload_end) = if entity_action == Some("死亡") {
                let start = action_frame.map_or(0, |frame| frame.saturating_add(1));
                (start, start.saturating_add(3))
            } else {
                (0, death_action.frames.max(1) as usize)
            };
            for frame in preload_start..preload_end {
                if let Some(url) = frame_url_with_override(
                    descriptor,
                    entity.direction,
                    Some("死亡"),
                    seconds,
                    Some(frame),
                ) {
                    registry.image(assets, url);
                }
            }
        }
        let name_label = entity_label(entity);
        let dead = entity.state == 8 || entity.kind == "corpse";
        let is_teammate = entity.kind == "player"
            && world
                .team
                .members
                .iter()
                .any(|member| member.name == entity.name);
        let stealth_alpha =
            xlqy_core::entity_stealth_alpha(entity, viewer_find_hide, is_teammate);
        let stealthed = stealth_alpha > 0;
        let (remote_show_life, remote_show_guild) = if stealthed {
            (false, false)
        } else {
            actor_overlay_visibility(
                dead,
                &entity.kind,
                system_options[ui::SystemOption::CharacterLife.index()],
                system_options[ui::SystemOption::GuildTitle.index()],
            )
        };
        spawn_actor(
            commands,
            assets,
            &entity.id,
            name_label.as_deref().unwrap_or_default(),
            &entity.kind,
            Some(&entity.item_icon),
            entity.sprite.as_ref(),
            entity.direction,
            entity_action,
            Vec2::new(position.x, position.y),
            render_camera,
            scale,
            seconds,
            action_frame,
            entity_depths.get(index).copied().unwrap_or_default(),
            name_color(entity),
            remote_show_life.then_some((
                overlay_debug.life(Some(&entity.id), entity.hp, entity.hp_max),
                entity.hp_max,
            )),
            show_life_numbers,
            !stealthed
                && name_label.is_some()
                && actor_name_visible(
                    &entity.kind,
                    system_options[ui::SystemOption::CharacterName.index()],
                    system_options[ui::SystemOption::ItemName.index()],
                    hovered_entity == Some(entity.id.as_str()),
                ),
            &entity.guild_name,
            &entity.guild_title,
            remote_show_guild,
            if entity.kind == "player" && !dead && !stealthed {
                &entity.active_title
            } else {
                ""
            },
            entity.active_title_tier,
            Some(entity.state),
            registry,
            font,
        );
        let remote_lift = entity_lifts.get(index).copied().unwrap_or(0);
        let remote_mounted = entity.kind == "player"
            && (matches!(entity.state, 4 | 5)
                || entity.sprite.as_ref().is_some_and(|sprite| {
                    sprite.frame_base.trim_start_matches('/').starts_with("mount/")
                }));
        if stealth_alpha != 1 && (remote_mounted || (entity.kind == "player" && remote_lift > 0)) {
            spawn_ground_shadow(
                commands,
                &entity.id,
                Vec2::new(position.x, position.y + remote_lift as f32),
                render_camera,
                scale,
                entity_depths.get(index).copied().unwrap_or_default(),
                registry,
            );
        }
        if show_overhead_chat && entity.kind == "player" && !dead {
            if let Some(bubble) = registry
                .overhead_chat
                .active_text(&entity.name, seconds)
                .map(str::to_owned)
            {
                let overlay_top = overlay_frame_top(
                    Vec2::new(position.x, position.y),
                    entity.sprite.as_ref(),
                    entity.direction,
                    entity_action,
                );
                chat_bubble::draw(
                    commands,
                    &entity.id,
                    &bubble,
                    position.x,
                    overlay_top,
                    remote_show_guild && guild_label(&entity.guild_name, &entity.guild_title).is_some(),
                    entity.on_sale,
                    render_camera,
                    scale,
                    entity_depths.get(index).copied().unwrap_or_default(),
                    registry,
                    font,
                );
            }
        }
        let mark = task_mark::applies(entity)
            .then(|| crate::runtime::inbox::npc_task_marks::mark(&world.char.map, &entity.name))
            .flatten();
        task_mark::draw(
            commands,
            assets,
            registry,
            entity,
            mark,
            entity_action,
            Vec2::new(position.x, position.y),
            render_camera,
            scale,
            seconds,
            entity_depths.get(index).copied().unwrap_or_default(),
        );
        if let corpse_fade::Presentation::Fading(opacity) = presentation {
            corpse_fade::apply(
                commands,
                registry.entities.get(&format!("actor.{}.sprite", entity.id)).copied(),
                opacity,
            );
        } else if stealth_alpha > 0 {
            let opacity = f32::from(stealth_alpha) / 32.0;
            corpse_fade::apply(
                commands,
                registry.entities.get(&format!("actor.{}.sprite", entity.id)).copied(),
                opacity,
            );
            corpse_fade::apply(
                commands,
                registry
                    .entities
                    .get(&format!("actor.{}.cloth_effect", entity.id))
                    .copied(),
                opacity,
            );
        }
        if matches!(
            entity.kind.as_str(),
            "enemy" | "corpse" | "npc" | "player" | "pet" | "summon"
        ) {
            let top = overlay_frame_top(
                Vec2::new(position.x, position.y),
                entity.sprite.as_ref(),
                entity.direction,
                entity_action,
            );
            // A dead monster's life is zero: its killing blow (RecvNpcDie).
            let dead = entity.state == 8 || entity.kind == "corpse";
            combat.0.observe_life(
                &entity.id,
                if dead { 0 } else { entity.hp },
                if entity.kind == "enemy" || entity.kind == "corpse" { Owner::Monster } else { Owner::Actor },
                Vec2::new(position.x, top - super::hurt_numbers::ABOVE_FRAME_TOP),
                npc_deaths.get(&entity.id).copied(),
            );
        }
        if entity.on_sale {
            if let Some(a) = registry.overhead_titles.iter_mut().find(|a| a.actor_id == entity.id) {
                a.on_sale = true;
                a.head_logical[1] -= 34.0;
            }
            spawn_vending_sign(
                commands,
                assets,
                &entity.id,
                &entity.sale_ad,
                entity.sprite.as_ref(),
                entity.direction,
                Some("打坐"),
                vending_sign::has_overhead_badge(
                    &entity.guild_name,
                    &entity.school,
                    &entity.active_title,
                ),
                Vec2::new(position.x, position.y),
                render_camera,
                scale,
                entity_depths.get(index).copied().unwrap_or_default(),
                vending_sign_hover.entity_id.as_deref() == Some(entity.id.as_str()),
                registry,
                font,
            );
        }
    }
    for (index, portal) in world.portals.iter().enumerate() {
        if cull_far_actors
            && ((portal.x as f32 - render_camera.x).abs() > cull_rx
                || (portal.y as f32 - render_camera.y).abs() > cull_ry)
        {
            continue;
        }
        let base = Vec2::new((portal.x as f32 - render_camera.x) * scale, -(portal.y as f32 - render_camera.y) * scale);
        registry.upsert_text2d(
            commands,
            format!("portal.{index}"),
            crate::game_ui::theme::display_text(xlqy_core::tr!(
                "传送 · {}",
                portal.to
            )),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(12.0 * scale),
                ..default()
            },
            TextColor(Color::srgb(0.80, 0.70, 0.95)),
            Transform::from_xyz(
                base.x,
                base.y,
                portal_depths.get(index).copied().unwrap_or_default() + 10.0,
            ),
        );
    }
    let anchor = local_hurt_anchor(walker, player_descriptor, direction, action);
    combat.0.observe_life("player.local", world.char.life[0], Owner::Local, anchor, None);
    combat.0.observe_exp(world.char.exp, anchor);
    combat.0.retain_actors(|id| {
        id == "player.local" || world.entities.iter().any(|entity| entity.id == id)
    });
    super::hurt_numbers::draw(commands, assets, &combat.0, render_camera, scale, registry);
}

/// Ground shadow for mounted riders (`m_Z = 60`) and airborne jumpers
/// (`m_Z = jump.z`), drawn at ground `(X, Y)` beneath the body sprite
/// (`KmObj.cpp:111-118`) and never lit by hover brighten.
fn spawn_ground_shadow(
    commands: &mut Commands,
    id: &str,
    ground_position: Vec2,
    camera: Vec2,
    scale: f32,
    depth: f32,
    registry: &mut WorldVisualRegistry,
) {
    let screen = Vec2::new(
        (ground_position.x - camera.x) * scale,
        -(ground_position.y - camera.y) * scale,
    );
    registry.upsert(
        commands,
        format!("actor.{id}.ground_shadow"),
        (
            Sprite::from_color(
                Color::srgba(0.0, 0.0, 0.0, 0.35),
                Vec2::new(42.0 * scale, 16.0 * scale),
            ),
            Transform::from_xyz(screen.x, screen.y, depth - 0.005),
        ),
    );
}

fn actor_name_visible(
    kind: &str,
    show_character_name: bool,
    show_item_name: bool,
    hovered: bool,
) -> bool {
    match kind {
        "player" => show_character_name,
        "item" => show_item_name || hovered,
        _ => true,
    }
}

/// Original `KmObj::DrawLife` (`KmObj.cpp:262-263`) and `KmMpc::DrawMenpai`
/// (`KmMpc.cpp:148-149`) hide life bars and guild labels once an actor dies.
fn actor_overlay_visibility(
    dead: bool,
    kind: &str,
    show_character_life: bool,
    show_guild_title: bool,
) -> (bool, bool) {
    if dead {
        return (false, false);
    }
    let show_life = matches!(kind, "enemy" | "player" | "pet" | "summon")
        && (kind != "player" || show_character_life);
    (show_life, show_guild_title)
}

fn local_hurt_anchor(
    walker: &crate::Walker,
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: &str,
) -> Vec2 {
    let draw_pos = crate::movement_sync::jump_draw_position(walker);
    let top = overlay_frame_top(draw_pos, descriptor, direction, Some(action));
    Vec2::new(draw_pos.x, top - super::hurt_numbers::ABOVE_FRAME_TOP)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
