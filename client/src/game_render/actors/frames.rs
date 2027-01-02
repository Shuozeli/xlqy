//! Which picture of an actor to load and where it stands.

use super::*;

pub(super) fn first_frame_offset_y(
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

pub(super) fn actor_clip_frame_urls(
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
pub(super) fn loading_placeholder_style(id: &str, actor_kind: &str) -> (Color, Vec2) {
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

/// Ground shadow for mounted riders (`m_Z = 60`) and airborne jumpers
/// (`m_Z = jump.z`), drawn at ground `(X, Y)` beneath the body sprite
/// (`KmObj.cpp:111-118`) and never lit by hover brighten.
pub(super) fn spawn_ground_shadow(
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

/// Original `KmObj::DrawLife` (`KmObj.cpp:262-263`) and `KmMpc::DrawMenpai`
/// (`KmMpc.cpp:148-149`) hide life bars and guild labels once an actor dies.
pub(super) fn actor_overlay_visibility(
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

pub(super) fn actor_name_visible(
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

pub(super) fn local_hurt_anchor(
    walker: &crate::Walker,
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: &str,
) -> Vec2 {
    let draw_pos = crate::movement_sync::jump_draw_position(walker);
    let top = overlay_frame_top(draw_pos, descriptor, direction, Some(action));
    Vec2::new(draw_pos.x, top - super::super::hurt_numbers::ABOVE_FRAME_TOP)
}
