//! Source clothes aura (衣服特效) drawn over a player body.

mod placement;
#[cfg(test)]
mod tests;

use bevy::{prelude::*, sprite::Anchor};

use crate::{game_render::WorldVisualRegistry, ui};

pub(crate) use placement::placement;

/// Upsert `actor.{id}.cloth_effect` just above the body sprite at `depth`
/// (painter slots are 0.01 apart, so +0.005 stays below the next drawable).
/// Normal per-pixel alpha, like the source `DrawAlpha`.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    commands: &mut Commands,
    assets: &AssetServer,
    registry: &mut WorldVisualRegistry,
    id: &str,
    descriptor: Option<&ui::Sprite>,
    action: Option<&str>,
    seconds: f64,
    base: Vec2,
    scale: f32,
    depth: f32,
) {
    let Some(aura) = descriptor.and_then(|descriptor| placement(descriptor, action, seconds))
    else {
        return;
    };
    let size = aura.rect.size();
    let image = registry.image(
        assets,
        crate::static_asset_url(&format!("assets/{}", aura.sheet)),
    );
    let tint = xlqy_core::v3_ui::aura_tint_rgba(aura.aura_tint);
    registry.upsert(
        commands,
        format!("actor.{id}.cloth_effect"),
        (
            Sprite {
                image,
                color: Color::srgba(tint[0], tint[1], tint[2], tint[3]),
                custom_size: Some(size * scale),
                rect: Some(aura.rect),
                ..default()
            },
            Anchor(Vec2::new(
                aura.center.x / size.x - 0.5,
                0.5 - aura.center.y / size.y,
            )),
            Transform::from_xyz(base.x, base.y - aura.drop_y * scale, depth + 0.005),
        ),
    );
}
