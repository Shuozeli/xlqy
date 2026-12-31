//! The frame each actor was drawn with, for click picking.
//!
//! `KmObj::PtInObj` (blade2/src/KmObj.cpp:395-439) hit-tests the current
//! frame's minimal box (`TmImgFrame` `OffsetX/OffsetY/Width/Height`, the
//! visible pixels) placed at `m_X - CenterX`, `m_Y - CenterY - m_Z`, so a
//! click anywhere on a monster's body, head or feet selects it. After the
//! crops are applied this records that box for every actor sprite into
//! [`ActorFrames`]; the cursor, the world click and the quick-skill aim read
//! it on the next frame, which is the frame the player saw.
//!
//! Single-frame actor images are already cropped to their visible pixels
//! (`image_crop`), so their sprite is the box. Monster, pet and summon
//! atlases (`xlqy://sheet/...`) draw a whole cell with its transparent
//! margin; their visible part comes from a coarse alpha map recorded while
//! the atlas pixels are still on the CPU.

mod alpha;

#[cfg(test)]
mod tests;

pub(crate) use alpha::AlphaBlocks;

use bevy::platform::collections::HashMap;

use bevy::asset::AssetEvent;
use bevy::math::Rect;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::sprite::Anchor;

use super::actor_frame_intent::ActorFrameIntent;
use super::image_crop::ImageCrops;
use crate::object_selection::{ActorFrame, ActorFrames};

pub(crate) struct ActorPickFramesPlugin;

impl Plugin for ActorPickFramesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AtlasAlpha>()
            .init_resource::<ActorFrames>()
            .add_systems(
                PostUpdate,
                (
                    record_atlas_alpha.after(bevy::asset::AssetEventSystems),
                    record_actor_frames.after(super::image_crop::CropSystems),
                )
                    .run_if(crate::runtime::window_idle::drawn),
            );
    }
}

/// Alpha maps of the loaded actor atlases, kept while the image lives.
#[derive(Resource, Default)]
pub(crate) struct AtlasAlpha {
    maps: HashMap<AssetId<Image>, AlphaBlocks>,
}

impl AtlasAlpha {
    pub(crate) fn get(&self, id: AssetId<Image>) -> Option<&AlphaBlocks> {
        self.maps.get(&id)
    }
}

/// Monster, NPC, pet and summon atlases (`sprite::sheet_frame_with_override`).
pub(crate) fn is_actor_atlas_path(path: &str) -> bool {
    path.starts_with("xlqy://sheet/")
}

/// After `AssetEventSystems`: a new atlas still holds its pixels until the
/// render world extracts it at the end of the frame.
fn record_atlas_alpha(
    mut events: MessageReader<AssetEvent<Image>>,
    images: Res<Assets<Image>>,
    server: Res<AssetServer>,
    mut atlas: ResMut<AtlasAlpha>,
) {
    for event in events.read() {
        match *event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                let wanted = server
                    .get_path(id)
                    .is_some_and(|path| is_actor_atlas_path(&path.to_string()));
                if !wanted {
                    continue;
                }
                let Some(image) = images.get(id) else {
                    continue;
                };
                let rgba8 = matches!(
                    image.texture_descriptor.format,
                    TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm
                );
                let size = image.texture_descriptor.size;
                let blocks = image
                    .data
                    .as_deref()
                    .filter(|_| rgba8)
                    .and_then(|data| AlphaBlocks::from_rgba(data, size.width, size.height));
                match blocks {
                    Some(blocks) => {
                        atlas.maps.insert(id, blocks);
                    }
                    // Already extracted: keep the map from the first upload.
                    None if image.data.is_none() => {}
                    None => {
                        atlas.maps.remove(&id);
                    }
                }
            }
            AssetEvent::Removed { id } | AssetEvent::Unused { id } => {
                atlas.maps.remove(&id);
            }
            AssetEvent::LoadedWithDependencies { .. } => {}
        }
    }
}

/// The part of the drawn region that holds visible pixels, in texture
/// pixels, or `None` when it cannot be known (an atlas cell without its
/// alpha map would otherwise cover the whole transparent cell).
pub(crate) fn visible_region(
    region: Rect,
    from_atlas: bool,
    cropped: bool,
    alpha: Option<&AlphaBlocks>,
) -> Option<Rect> {
    if let Some(alpha) = alpha {
        return alpha.visible_in(region);
    }
    // A cropped image is drawn at its visible box already; a whole plain
    // image (an item icon) is its own frame.
    (cropped || !from_atlas).then_some(region)
}

/// The visible box of a sprite as offsets from its anchor point (the feet),
/// in source pixels with y down. `size` is the drawn size in world-render
/// pixels (`scale` per source pixel), `anchor` the Bevy anchor (y up),
/// `region` the drawn texture area and `visible` its visible part.
pub(crate) fn frame_offsets(
    size: Vec2,
    anchor: Vec2,
    region: Rect,
    visible: Rect,
    scale: f32,
) -> Option<(Vec2, Vec2)> {
    let region_size = region.size();
    if size.x <= 0.0 || size.y <= 0.0 || region_size.x <= 0.0 || region_size.y <= 0.0 {
        return None;
    }
    if scale <= 0.0 || visible.is_empty() {
        return None;
    }
    // The drawn region's top-left relative to the anchor, y down.
    let top_left = Vec2::new((-0.5 - anchor.x) * size.x, (anchor.y - 0.5) * size.y);
    let per_texel = size / region_size;
    let min = top_left + (visible.min - region.min) * per_texel;
    let max = top_left + (visible.max - region.min) * per_texel;
    Some((min / scale, max / scale))
}

/// After the crops: record where every actor body sprite was drawn.
#[allow(clippy::type_complexity)]
fn record_actor_frames(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    walker: Res<crate::Walker>,
    images: Res<Assets<Image>>,
    crops: Res<ImageCrops>,
    atlas: Res<AtlasAlpha>,
    sprites: Query<(&Name, &ActorFrameIntent, &Sprite, &Anchor, &Transform)>,
    mut frames: ResMut<ActorFrames>,
) {
    frames.clear();
    let Ok(window) = windows.single() else {
        return;
    };
    // World sprites are placed at `(world - camera) * scale` (world_sync).
    let plane_scale = crate::game_ui::root::logical_scale(window.width(), window.height());
    let scale = walker.view.world_scale(plane_scale);
    for (name, intent, sprite, anchor, transform) in &sprites {
        let id = sprite.image.id();
        if sprite.image == Handle::default() {
            continue;
        }
        let Some(image_size) = images.get(id).map(|image| image.size_f32()) else {
            continue;
        };
        let region = sprite
            .rect
            .unwrap_or_else(|| Rect::from_corners(Vec2::ZERO, image_size));
        let size =
            sprite.custom_size.unwrap_or_else(|| region.size()) * transform.scale.truncate().abs();
        let Some(visible) = visible_region(
            region,
            sprite.rect.is_some(),
            crops.get(id).is_some(),
            atlas.get(id),
        ) else {
            continue;
        };
        let Some((min, max)) = frame_offsets(size, anchor.0, region, visible, scale) else {
            continue;
        };
        let feet = Vec2::new(intent.world_position[0], intent.world_position[1]);
        frames.insert(name.as_str(), ActorFrame { feet, min, max });
    }
}
