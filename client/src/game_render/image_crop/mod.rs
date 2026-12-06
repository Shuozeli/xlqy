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

impl Plugin for ImageCropPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ImageCrops>().add_systems(
            PostUpdate,
            (systems::crop_new_images, systems::apply_crops)
                .chain()
                .after(bevy::asset::AssetEventSystems)
                .before(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
        );
    }
}
