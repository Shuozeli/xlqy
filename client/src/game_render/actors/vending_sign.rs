//! The 摆摊 sign above a vending player: its world rectangle (shared with
//! the click picker) and the sign image plus advertisement text.
use bevy::prelude::*;

use super::overlay_frame_top;
use crate::{game_render::WorldVisualRegistry, ui};

const VENDING_SIGN_WIDTH: f32 = 119.0;
const VENDING_SIGN_HEIGHT: f32 = 19.0;

pub fn has_overhead_badge(guild_name: &str, school: &str, active_title: &str) -> bool {
    !guild_name.is_empty() || !school.is_empty() || !active_title.trim().is_empty()
}

pub fn vending_sign_world_rect(
    world_position: Vec2,
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: Option<&str>,
    has_school: bool,
) -> Rect {
    let top = overlay_frame_top(world_position, descriptor, direction, action)
        - 40.0
        - if has_school { 18.0 } else { 0.0 };
    Rect::from_corners(
        Vec2::new(world_position.x - 60.0, top),
        Vec2::new(
            world_position.x - 60.0 + VENDING_SIGN_WIDTH,
            top + VENDING_SIGN_HEIGHT,
        ),
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_vending_sign(
    commands: &mut Commands,
    assets: &AssetServer,
    id: &str,
    advertisement: &str,
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: Option<&str>,
    has_school: bool,
    world_position: Vec2,
    camera: Vec2,
    scale: f32,
    depth: f32,
    hovered: bool,
    registry: &mut WorldVisualRegistry,
    font: &Handle<Font>,
) {
    let rect = vending_sign_world_rect(world_position, descriptor, direction, action, has_school);
    let center = rect.center();
    let screen = Vec2::new(
        (center.x - camera.x) * scale,
        -(center.y - camera.y) * scale,
    );
    let image = registry.image(
        assets,
        crate::static_asset_url("assets/ui/items/vending-sign_f000.png"),
    );
    registry.upsert(
        commands,
        format!("actor.{id}.vending_sign"),
        (
            Name::new(format!("{id}.vending_sign")),
            Sprite {
                image,
                custom_size: Some(Vec2::new(VENDING_SIGN_WIDTH, VENDING_SIGN_HEIGHT) * scale),
                ..default()
            },
            Transform::from_xyz(screen.x, screen.y, depth + 11.0),
        ),
    );
    registry.upsert(
        commands,
        format!("actor.{id}.vending_text"),
        (
            Text2d::new(crate::game_ui::theme::display_text(advertisement)),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(12.0 * scale),
                ..default()
            },
            TextColor(if hovered {
                Color::srgb_u8(255, 255, 50)
            } else {
                Color::srgb_u8(50, 255, 50)
            }),
            Transform::from_xyz(screen.x, screen.y, depth + 12.0),
        ),
    );
}
