//! Draw `KmHurtEffect` numbers as the exported original digit images.

use bevy::{prelude::*, sprite::Anchor};

use super::model::{layout, motion, Glyph, HurtState};
use crate::game_render::WorldVisualRegistry;

/// `\Face\数字N.img` frames are 9 x 13; `\Face\经验.img` is 36 x 17.
pub const DIGIT_SIZE: Vec2 = Vec2::new(9.0, 13.0);
pub const LABEL_SIZE: Vec2 = Vec2::new(36.0, 17.0);
/// Above actors, names and effects.
const DEPTH: f32 = 100.0;

/// The exported image of one glyph (tools/export_hurt_digits.py).
pub fn glyph_path(glyph: &Glyph) -> String {
    match glyph.frame {
        Some(digit) => format!(
            "assets/ui/hurt-numbers/digits-{}_f{digit:03}.png",
            glyph.kind
        ),
        None => "assets/ui/hurt-numbers/exp-label_f000.png".into(),
    }
}

/// Every digit and label image, for up-front loading.
pub fn all_paths() -> Vec<String> {
    (1..=4u8)
        .flat_map(|kind| {
            (0..10u8).map(move |digit| {
                glyph_path(&Glyph {
                    kind,
                    frame: Some(digit),
                    top_left: Vec2::ZERO,
                })
            })
        })
        .chain(["assets/ui/hurt-numbers/exp-label_f000.png".to_owned()])
        .collect()
}

pub(crate) fn draw(
    commands: &mut Commands,
    assets: &AssetServer,
    state: &HurtState,
    camera: Vec2,
    scale: f32,
    registry: &mut WorldVisualRegistry,
) {
    for (index, floater) in state.floaters.iter().enumerate() {
        let (rise, alpha) = motion(floater.age);
        for (slot, glyph) in layout(floater, rise).iter().enumerate() {
            let path = glyph_path(glyph);
            let url = crate::runtime_config::asset_urls::static_asset_url(&path);
            let image = registry.image(assets, url);
            let size = if glyph.frame.is_some() {
                DIGIT_SIZE
            } else {
                LABEL_SIZE
            };
            let x = (glyph.top_left.x - camera.x) * scale;
            let y = -(glyph.top_left.y - camera.y) * scale;
            // The image stem in the key makes the digit set observable.
            let stem = path
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .trim_end_matches(".png");
            let key = format!("combat.floater.{index}.{slot}.{stem}");
            registry.upsert(
                commands,
                key.clone(),
                (
                    Name::new(key),
                    Sprite {
                        image,
                        color: Color::srgba(1.0, 1.0, 1.0, alpha),
                        custom_size: Some(size * scale),
                        ..default()
                    },
                    Anchor::TOP_LEFT,
                    Transform::from_xyz(x, y, DEPTH + index as f32 * 0.001),
                ),
            );
        }
    }
}
