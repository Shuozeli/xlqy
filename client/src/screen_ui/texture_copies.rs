//! The window pictures are kept on the GPU only.
//!
//! `bevy_egui` leaves two more copies of each picture in memory: one beside
//! its handle, which nothing reads, and one in the image asset, for changes in
//! parts. Only the font is changed in parts. An enlarged picture of a whole
//! screen has 12 MB, so six animated heroes of the character creation filled
//! all the memory a WebAssembly client can have.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy_egui::{egui, EguiManagedTextures, EguiRenderOutput};

/// The texture that egui itself changes in parts.
const FONT: egui::TextureId = egui::TextureId::Managed(0);

/// Runs between the last change of a new picture and its way to the GPU.
pub(super) fn release(
    outputs: Query<(Entity, &EguiRenderOutput)>,
    textures: Option<ResMut<EguiManagedTextures>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(mut textures) = textures else { return };
    for (entity, output) in &outputs {
        for (id, _) in &output.textures_delta.set {
            let egui::TextureId::Managed(key) = *id else {
                continue;
            };
            let Some(texture) = textures.get_mut(&(entity, key)) else {
                continue;
            };
            texture.color_image = egui::ColorImage::default();
            if *id != FONT {
                if let Some(image) = images.get_mut_untracked(texture.handle.id()) {
                    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_goes_to_the_gpu_and_the_font_stays_to_be_changed() {
        // Arrange
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<EguiManagedTextures>()
            .add_systems(Update, (bevy_egui::update_egui_textures_system, release).chain());
        let picture = || {
            let image = egui::ColorImage::filled([8, 8], egui::Color32::WHITE);
            egui::epaint::ImageDelta::full(image, egui::TextureOptions::LINEAR)
        };
        let mut output = EguiRenderOutput::default();
        output.textures_delta.set = vec![(FONT, picture()), (egui::TextureId::Managed(1), picture())];
        let entity = app.world_mut().spawn(output).id();

        // Act
        app.update();

        // Assert
        let textures = app.world().resource::<EguiManagedTextures>();
        let images = app.world().resource::<Assets<Image>>();
        let usage = |id| images.get(&textures[&(entity, id)].handle).unwrap().asset_usage;
        assert!(textures.values().all(|texture| texture.color_image.pixels.is_empty()));
        assert_eq!(usage(0), RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD);
        assert_eq!(usage(1), RenderAssetUsages::RENDER_WORLD);
    }
}
