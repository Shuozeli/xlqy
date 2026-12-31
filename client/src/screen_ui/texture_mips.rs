//! Smaller levels (mipmaps) for the window pictures.
//!
//! The pictures ask egui for `mipmap_mode` (`root/sampling.rs`), but
//! `bevy_egui` drops that option and uploads one level only. The enlarged
//! pictures are four times the size they are drawn at, so without smaller
//! levels the GPU skips most of their pixels and thin lines and edges come
//! out jagged. The levels are added here, before the picture goes to the GPU.

use bevy::image::{ImageFilterMode, ImageSampler};
use bevy::prelude::*;
use bevy_egui::{egui, EguiManagedTextures, EguiPostUpdateSet, EguiRenderOutput};

pub struct TextureMipsPlugin;

impl Plugin for TextureMipsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            (add_mips, super::texture_copies::release)
                .chain()
                .after(EguiPostUpdateSet::PostProcessOutput),
        );
    }
}

fn add_mips(
    outputs: Query<(Entity, &EguiRenderOutput)>,
    textures: Option<Res<EguiManagedTextures>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(textures) = textures else { return };
    for (entity, output) in &outputs {
        for (id, delta) in &output.textures_delta.set {
            let egui::TextureId::Managed(id) = *id else {
                continue;
            };
            // A picture changed in parts (the font) keeps its single level.
            let Some(filter) = delta.options.mipmap_mode.filter(|_| delta.pos.is_none()) else {
                continue;
            };
            let Some(texture) = textures.get(&(entity, id)) else {
                continue;
            };
            // The output stays until the next drawn frame: do each one once.
            // A picture without data is on the GPU already (`texture_copies`).
            if images
                .get(&texture.handle)
                .is_some_and(|image| image.data.is_some() && image.texture_descriptor.mip_level_count == 1)
            {
                if let Some(mut image) = images.get_mut(&texture.handle) {
                    with_mips(&mut image, filter);
                }
            }
        }
    }
}

fn with_mips(image: &mut Image, filter: egui::TextureFilter) {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let Some(data) = image.data.as_mut() else {
        return;
    };
    if data.len() != width * height * 4 || data.is_empty() {
        return;
    }
    let levels = append_levels(data, width, height);
    image.texture_descriptor.mip_level_count = levels;
    if let ImageSampler::Descriptor(sampler) = &mut image.sampler {
        sampler.mipmap_filter = match filter {
            egui::TextureFilter::Nearest => ImageFilterMode::Nearest,
            egui::TextureFilter::Linear => ImageFilterMode::Linear,
        };
    }
}

/// Appends every half-size level down to 1x1 to the RGBA `data` and returns
/// how many levels there are now. The colours are premultiplied, so a plain
/// average gives transparent pixels no weight.
fn append_levels(data: &mut Vec<u8>, width: usize, height: usize) -> u32 {
    let (mut start, mut width, mut height, mut levels) = (0, width, height, 1);
    data.reserve(data.len() / 3 + 64);
    while width > 1 || height > 1 {
        let (next_width, next_height) = ((width / 2).max(1), (height / 2).max(1));
        let next_start = data.len();
        for y in 0..next_height {
            let rows = [y * 2, (y * 2 + 1).min(height - 1)];
            for x in 0..next_width {
                let columns = [x * 2, (x * 2 + 1).min(width - 1)];
                for channel in 0..4 {
                    let at = |row: usize, column: usize| {
                        u16::from(data[start + (row * width + column) * 4 + channel])
                    };
                    let sum = at(rows[0], columns[0])
                        + at(rows[0], columns[1])
                        + at(rows[1], columns[0])
                        + at(rows[1], columns[1]);
                    data.push(((sum + 2) / 4) as u8);
                }
            }
        }
        (start, width, height, levels) = (next_start, next_width, next_height, levels + 1);
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_level_is_the_average_of_the_one_above_down_to_one_pixel() {
        // Arrange: 4x2, the left half white, the right half clear.
        let (white, clear) = ([255; 4], [0; 4]);
        let mut data: Vec<u8> = [white, white, clear, clear, white, white, clear, clear].concat();

        // Act
        let levels = append_levels(&mut data, 4, 2);

        // Assert: 4x2, 2x1, 1x1.
        assert_eq!(levels, 3);
        assert_eq!(data[32..40], [white, clear].concat());
        assert_eq!(data[40..], [128; 4]);
    }

    #[test]
    fn sizes_that_are_not_powers_of_two_have_the_levels_the_gpu_expects() {
        for (width, height) in [(1usize, 1usize), (1, 5), (25, 26), (100, 104), (1280, 7)] {
            // Arrange
            let mut data = vec![9; width * height * 4];

            // Act
            let levels = append_levels(&mut data, width, height);

            // Assert
            let expected: usize = (0..levels)
                .map(|level| (width >> level).max(1) * (height >> level).max(1) * 4)
                .sum();
            assert_eq!(levels, width.max(height).ilog2() + 1, "{width}x{height}");
            assert_eq!(data.len(), expected, "{width}x{height}");
            assert!(data.iter().all(|value| *value == 9), "{width}x{height}");
        }
    }

    #[test]
    fn a_picture_gets_its_levels_once_and_the_filter_it_asked_for() {
        // Arrange
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<EguiManagedTextures>()
            .add_systems(
                Update,
                (bevy_egui::update_egui_textures_system, add_mips).chain(),
            );
        let options = crate::screen_ui::root::sampling::ui_texture_options();
        let picture = |options| {
            egui::epaint::ImageDelta::full(
                egui::ColorImage::filled([8, 8], egui::Color32::WHITE),
                options,
            )
        };
        let mut output = EguiRenderOutput::default();
        output.textures_delta.set = vec![
            (egui::TextureId::Managed(1), picture(options)),
            (
                egui::TextureId::Managed(2),
                picture(egui::TextureOptions::LINEAR),
            ),
        ];
        let entity = app.world_mut().spawn(output).id();

        // Act
        app.update();

        // Assert
        let textures = app.world().resource::<EguiManagedTextures>();
        let images = app.world().resource::<Assets<Image>>();
        let image = |id| images.get(&textures[&(entity, id)].handle).unwrap();
        assert_eq!(image(1).texture_descriptor.mip_level_count, 4);
        assert_eq!(image(1).data.as_ref().unwrap().len(), (64 + 16 + 4 + 1) * 4);
        let ImageSampler::Descriptor(sampler) = &image(1).sampler else {
            panic!("no sampler")
        };
        assert!(matches!(sampler.mipmap_filter, ImageFilterMode::Linear));
        assert_eq!(image(2).texture_descriptor.mip_level_count, 1);
    }
}
