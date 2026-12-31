//! Single-frame world images cropped to their visible pixels and drawn at
//! their source offsets, the way the original stores sprite frames
//! (`KmImgFile` `TmImgFrame`: a minimal box plus `OffsetX/OffsetY`).
//! Draw sites keep describing the full canvas; `apply_crops` submits the
//! cropped placement. See docs/design/original-image-pipeline.md.

mod bounds;
mod geometry;
mod systems;

#[cfg(test)]
mod bounds_tests;
#[cfg(test)]
mod geometry_tests;
#[cfg(test)]
mod render_snapshot_tests;
#[cfg(test)]
mod systems_tests;

pub(crate) use systems::ImageCrops;

use bevy::prelude::*;

pub(crate) struct ImageCropPlugin;

/// Cropping new images and submitting cropped placements; systems that read
/// final sprite placements run after it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CropSystems;

impl Plugin for ImageCropPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ImageCrops>().add_systems(
            PostUpdate,
            // Also while nothing is drawn: the box is lost after the upload.
            systems::take_block_boxes
                .after(bevy::asset::AssetEventSystems)
                .before(systems::crop_new_images),
        );
        app.add_systems(
            PostUpdate,
            (systems::crop_new_images, systems::apply_crops)
                .chain()
                .in_set(CropSystems)
                .run_if(crate::runtime::window_idle::drawn)
                .after(bevy::asset::AssetEventSystems)
                .before(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
        );
    }
}
