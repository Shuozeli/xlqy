//! The ! / ? image over a task NPC's head (source `KmNpc::m_Image[5]` set by
//! `KmTaskLog::NpcCanTask` / `VIPFlag`, painted by `KmObj::DrawImage`).

mod placement;
#[cfg(test)]
mod tests;

use bevy::{prelude::*, sprite::Anchor};
use xlqy_core::npc_task_marks::{mark_center, NpcTaskMarkKind, MARK_SIZE};

use crate::{game_render::WorldVisualRegistry, ui};

pub(crate) use placement::{applies, placement};

/// Upsert `actor.{id}.task_mark` for a marked living talk NPC, just above its
/// body at `depth` (the source paints it right after the body, before the
/// other actors of the painter order). Normal per-pixel alpha (`DrawAlpha`).
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    commands: &mut Commands,
    assets: &AssetServer,
    registry: &mut WorldVisualRegistry,
    entity: &ui::Entity,
    kind: Option<NpcTaskMarkKind>,
    action: Option<&str>,
    world_position: Vec2,
    camera: Vec2,
    scale: f32,
    seconds: f64,
    depth: f32,
) {
    let Some(kind) = kind.filter(|_| applies(entity)) else {
        return;
    };
    let mark = placement(
        kind,
        entity.sprite.as_ref(),
        entity.direction,
        action,
        world_position,
        seconds,
    );
    let image = registry.image(assets, crate::static_asset_url(&mark.url));
    let (center_x, center_y) = mark_center(kind);
    let size = Vec2::splat(MARK_SIZE);
    registry.upsert(
        commands,
        format!("actor.{}.task_mark", entity.id),
        (
            Sprite {
                image,
                custom_size: Some(size * scale),
                ..default()
            },
            Anchor(Vec2::new(center_x / size.x - 0.5, 0.5 - center_y / size.y)),
            Transform::from_xyz(
                (mark.world.x - camera.x) * scale,
                -(mark.world.y - camera.y) * scale,
                depth + 0.006,
            ),
        ),
    );
}
