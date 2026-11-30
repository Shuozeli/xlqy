//! Image loader that accepts the `xlqy` asset reader's in-process RGBA
//! frames (`package_assets::frames::raw`) and hands every other image to
//! Bevy's own `ImageLoader` unchanged.
//!
//! Generated actor frames are composed as RGBA. Without this loader each
//! frame had to be encoded as PNG for Bevy's PNG loader to decode it again.

use bevy::app::{App, Plugin};
use bevy::asset::io::{Reader, VecReader};
use bevy::asset::{AssetApp, AssetLoader, LoadContext};
use bevy::image::{
    CompressedImageFormats, Image, ImageLoader, ImageLoaderError, ImageLoaderSettings,
};
use bevy::reflect::TypePath;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::package_assets::frames::raw;

#[derive(TypePath)]
pub(crate) struct FrameImageLoader {
    images: ImageLoader,
}

impl AssetLoader for FrameImageLoader {
    type Asset = Image;
    type Settings = ImageLoaderSettings;
    type Error = ImageLoaderError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        settings: &ImageLoaderSettings,
        load_context: &mut LoadContext<'_>,
    ) -> Result<Image, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let bytes = match raw_image_owned(bytes, settings) {
            Ok(image) => return Ok(image),
            Err(bytes) => bytes,
        };
        let mut reader = VecReader::new(bytes);
        self.images.load(&mut reader, settings, load_context).await
    }

    fn extensions(&self) -> &[&str] {
        ImageLoader::SUPPORTED_FILE_EXTENSIONS
    }
}

/// The Bevy image for an owned raw frame without duplicating the pixel buffer.
fn raw_image_owned(bytes: Vec<u8>, settings: &ImageLoaderSettings) -> Result<Image, Vec<u8>> {
    let (width, height, pixels) = raw::into_rgba(bytes)?;
    Ok(build_raw_image(width, height, pixels, settings))
}

/// The Bevy image for a raw frame, or `None` for any other bytes.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn raw_image(bytes: &[u8], settings: &ImageLoaderSettings) -> Option<Image> {
    let (width, height, pixels) = raw::decode(bytes)?;
    Some(build_raw_image(width, height, pixels.to_vec(), settings))
}

fn build_raw_image(
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    settings: &ImageLoaderSettings,
) -> Image {
    let format = if settings.is_srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        format,
        settings.asset_usage,
    );
    image.sampler = settings.sampler.clone();
    image
}

/// Registers the loader after Bevy's: the last loader registered for an
/// extension and asset type wins, and Bevy registers `ImageLoader` in
/// `TexturePlugin::finish`, so registration waits for `cleanup`.
pub(crate) struct FrameImagePlugin;

impl Plugin for FrameImagePlugin {
    fn build(&self, _app: &mut App) {}

    fn cleanup(&self, app: &mut App) {
        let formats = app
            .world()
            .get_resource::<bevy::image::CompressedImageFormatSupport>()
            .map_or(CompressedImageFormats::NONE, |support| support.0);
        app.register_asset_loader(FrameImageLoader {
            images: ImageLoader::new(formats),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_frame_becomes_an_rgba_image_of_its_size() {
        // Arrange
        let frame = image::RgbaImage::from_raw(2, 3, vec![5; 24]).unwrap();
        let bytes = raw::encode(&frame);

        // Act
        let image = raw_image(&bytes, &ImageLoaderSettings::default()).unwrap();

        // Assert
        assert_eq!(image.texture_descriptor.size.width, 2);
        assert_eq!(image.texture_descriptor.size.height, 3);
        assert_eq!(
            image.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb
        );
        assert_eq!(image.data.as_deref(), Some(&[5_u8; 24][..]));
    }

    /// A runtime image (map tile, actor frame or sheet, effect) is only drawn.
    /// Its decoded pixels must leave WASM memory once they are on the GPU:
    /// a long session streams thousands of them, and the CPU copies of the
    /// retained ones filled the 4 GiB WASM heap (「玩久了就卡住了」).
    #[test]
    fn runtime_images_keep_no_cpu_copy_after_upload() {
        use bevy::asset::io::memory::{Dir, MemoryAssetReader};
        use bevy::asset::io::{AssetSourceBuilder, AssetSourceId};
        use bevy::asset::{AssetPlugin, AssetServer, Assets, RenderAssetUsages};
        use bevy::prelude::MinimalPlugins;

        // Arrange: one raw RGBA frame behind the default asset source.
        let dir = Dir::default();
        let frame = image::RgbaImage::from_raw(2, 2, vec![9; 16]).unwrap();
        dir.insert_asset(std::path::Path::new("frame.png"), raw::encode(&frame));
        let mut app = App::new();
        app.register_asset_source(
            AssetSourceId::Default,
            AssetSourceBuilder::new(move || Box::new(MemoryAssetReader { root: dir.clone() })),
        );
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .register_asset_loader(FrameImageLoader {
                images: ImageLoader::new(CompressedImageFormats::NONE),
            });

        // Act
        let handle = crate::load_runtime_image(app.world().resource::<AssetServer>(), "frame.png");
        for _ in 0..500 {
            app.update();
            if app.world().resource::<Assets<Image>>().contains(&handle) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }

        // Assert: render-world only, so extraction moves the pixels out.
        let image = app.world().resource::<Assets<Image>>().get(&handle).unwrap();
        assert_eq!(image.asset_usage, RenderAssetUsages::RENDER_WORLD);
    }

    #[test]
    fn png_bytes_are_left_to_the_image_loader() {
        // Arrange
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

        // Act
        let image = raw_image(png, &ImageLoaderSettings::default());

        // Assert
        assert!(image.is_none());
    }
}
