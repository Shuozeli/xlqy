//! Crop newly loaded world images before their first upload, then submit
//! every sprite that shows one at its source position.

use bevy::platform::collections::{HashMap, HashSet};

use bevy::asset::AssetEvent;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::sprite::Anchor;

use super::bounds::{copy_area, opaque_bounds, padded};
use crate::package_assets::blocks::KeptBox;

use super::geometry::{authored_now, cropped, Crop, Placement};

/// Cropped images by id, kept while the image is alive.
#[derive(Resource, Default)]
pub(crate) struct ImageCrops {
    crops: HashMap<AssetId<Image>, Crop>,
    /// Block pictures, which were cut before they were stored.
    cut_before: HashSet<AssetId<Image>>,
}

impl ImageCrops {
    pub(crate) fn get(&self, id: AssetId<Image>) -> Option<Crop> {
        self.crops.get(&id).copied()
    }

    #[cfg(test)]
    pub(crate) fn insert(&mut self, id: AssetId<Image>, crop: Crop) {
        self.crops.insert(id, crop);
    }
}

/// Single-frame world sprites: effect frames, map objects and composed
/// actor frames. Atlases (`/sheets/`) select sub-images with `rect` and are
/// left whole; tiles are opaque; the UI loads through egui.
pub(crate) fn is_cropped_path(path: &str) -> bool {
    const FRAME_DIRECTORIES: [&str; 7] = [
        "/assets/skills/",
        "/assets/hd/skills/",
        "/assets/img/",
        "/assets/hd/img/",
        "generated/player/",
        "generated/sprite/",
        "generated/mount/",
    ];
    !path.contains("/sheets/") && FRAME_DIRECTORIES.iter().any(|part| path.contains(part))
}

/// Crops an RGBA8 image to its visible pixels plus a one-pixel transparent
/// border. `None` when the image is not a plain RGBA8 frame, holds no CPU
/// pixels, or has nothing to crop.
pub(crate) fn crop_in_place(image: &mut Image) -> Option<Crop> {
    let descriptor = &image.texture_descriptor;
    let rgba8 = matches!(
        descriptor.format,
        TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm
    );
    if !rgba8 || descriptor.mip_level_count != 1 || descriptor.size.depth_or_array_layers != 1 {
        return None;
    }
    let (full_width, full_height) = (descriptor.size.width, descriptor.size.height);
    let data = image.data.as_ref()?;
    let area = match opaque_bounds(data, full_width, full_height) {
        Some(bounds) => padded(bounds, full_width, full_height),
        None if full_width > 0 && full_height > 0 => (0, 0, 1, 1),
        None => return None,
    };
    if area == (0, 0, full_width, full_height) {
        return None;
    }
    image.data = Some(copy_area(data, full_width, area));
    image.texture_descriptor.size = Extent3d {
        width: area.2,
        height: area.3,
        depth_or_array_layers: 1,
    };
    Some(Crop {
        x: area.0,
        y: area.1,
        width: area.2,
        height: area.3,
        full_width,
        full_height,
    })
}

/// After `AssetEventSystems`: takes the box that a block picture was cut from
/// (`package_assets::blocks`), which travels behind its blocks.
pub(crate) fn take_block_boxes(
    mut events: MessageReader<AssetEvent<Image>>,
    mut images: ResMut<Assets<Image>>,
    mut crops: ResMut<ImageCrops>,
) {
    for event in events.read() {
        let AssetEvent::Added { id } = *event else {
            continue;
        };
        let data = images
            .get_mut_untracked(id)
            .and_then(|image| image.data.as_mut());
        if let Some(kept) = data.and_then(crate::package_assets::blocks::split_off) {
            let KeptBox {
                x,
                y,
                width,
                height,
                full_width,
                full_height,
            } = kept;
            crops.cut_before.insert(id);
            crops.crops.insert(
                id,
                Crop {
                    x,
                    y,
                    width,
                    height,
                    full_width,
                    full_height,
                },
            );
        }
    }
}

/// After `AssetEventSystems`: an image added this frame still holds its
/// pixels until the render world extracts it at the end of the frame.
pub(crate) fn crop_new_images(
    mut events: MessageReader<AssetEvent<Image>>,
    mut images: ResMut<Assets<Image>>,
    server: Res<AssetServer>,
    mut crops: ResMut<ImageCrops>,
) {
    for event in events.read() {
        match *event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                let wanted = server
                    .get_path(id)
                    .is_some_and(|path| is_cropped_path(&path.to_string()));
                // `get_mut_untracked`: re-uploading is the render world's job
                // for this same event; a tracked edit would queue a second one.
                let Some(image) = images.get_mut_untracked(id).filter(|_| wanted) else {
                    continue;
                };
                if image.data.is_none() {
                    continue; // Already extracted: the uploaded texture is unchanged.
                }
                if crops.cut_before.contains(&id) {
                    continue; // Cut before it was stored (`take_block_boxes`).
                }
                crops.crops.remove(&id);
                if let Some(crop) = crop_in_place(image) {
                    crops.crops.insert(id, crop);
                }
            }
            AssetEvent::Removed { id } | AssetEvent::Unused { id } => {
                crops.crops.remove(&id);
                crops.cut_before.remove(&id);
            }
            AssetEvent::LoadedWithDependencies { .. } => {}
        }
    }
}

/// The source placement a draw site asked for and the placement submitted
/// for the cropped texture.
#[derive(Component, Debug)]
pub(crate) struct CropRecord {
    authored: Placement,
    submitted: Placement,
}

/// Before `VisibilitySystems::CalculateBounds`, so bounds and culling use the
/// cropped placement. Draw sites keep describing the full canvas.
pub(crate) fn apply_crops(
    mut commands: Commands,
    crops: Res<ImageCrops>,
    mut sprites: Query<(Entity, &mut Sprite, &mut Anchor, Option<&mut CropRecord>)>,
) {
    for (entity, mut sprite, mut anchor, record) in &mut sprites {
        let current = Placement {
            size: sprite.custom_size,
            anchor: anchor.0,
            rect: sprite.rect,
        };
        let Some(crop) = crops.get(sprite.image.id()) else {
            if let Some(record) = record {
                // Now an uncropped image: restore the fields the site kept.
                let authored = authored_now(&current, &record.authored, &record.submitted);
                submit(&mut sprite, &mut anchor, &current, &authored);
                commands.entity(entity).remove::<CropRecord>();
            }
            continue;
        };
        let authored = match &record {
            Some(record) => authored_now(&current, &record.authored, &record.submitted),
            None => current,
        };
        let submitted = cropped(&crop, &authored);
        submit(&mut sprite, &mut anchor, &current, &submitted);
        match record {
            Some(mut record) => {
                if record.authored != authored || record.submitted != submitted {
                    record.authored = authored;
                    record.submitted = submitted;
                }
            }
            None => {
                commands.entity(entity).try_insert(CropRecord {
                    authored,
                    submitted,
                });
            }
        }
    }
}

fn submit(
    sprite: &mut Mut<Sprite>,
    anchor: &mut Mut<Anchor>,
    current: &Placement,
    next: &Placement,
) {
    if current.size != next.size || current.rect != next.rect {
        sprite.custom_size = next.size;
        sprite.rect = next.rect;
    }
    if current.anchor != next.anchor {
        anchor.0 = next.anchor;
    }
}
