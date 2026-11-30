use std::fs::OpenOptions;
use std::path::Path;

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};

use super::Scenario;

const MIN_COLORED_PIXELS: usize = 1_000;

fn has_visible_content(image: &image::RgbImage) -> bool {
    image
        .pixels()
        .filter(|pixel| pixel.0.iter().any(|channel| *channel > 4))
        .take(MIN_COLORED_PIXELS)
        .count()
        == MIN_COLORED_PIXELS
}

pub(super) fn login_image_ready(path: &Path) -> Result<bool, String> {
    if !path.is_file() {
        return Ok(false);
    }
    // The generic login observer may still be writing the PNG. A partial
    // decode is retried by the stage timeout rather than treated as a failure.
    let Ok(image) = image::open(path) else {
        return Ok(false);
    };
    if !has_visible_content(&image.to_rgb8()) {
        return Err(format!(
            "native login GPU screenshot is blank: {}",
            path.display()
        ));
    }
    Ok(true)
}

pub(super) fn request(
    world: &mut World,
    target: Handle<Image>,
    path: &Path,
    label: &'static str,
) -> Result<(), String> {
    if path.exists() {
        return Err(format!(
            "native E2E screenshot already exists: {}",
            path.display()
        ));
    }
    let path = path.to_owned();
    world.spawn(Screenshot::image(target)).observe(
        move |captured: On<ScreenshotCaptured>, mut scenario: ResMut<Scenario>| {
            let saved = (|| -> Result<(), String> {
                let dynamic = captured
                    .image
                    .clone()
                    .try_into_dynamic()
                    .map_err(|error| format!("decode {label} GPU frame: {error}"))?;
                let rgb = dynamic.to_rgb8();
                if !has_visible_content(&rgb) {
                    return Err(format!("native {label} GPU screenshot is blank"));
                }
                let mut file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)
                    .map_err(|error| format!("create {}: {error}", path.display()))?;
                image::DynamicImage::ImageRgb8(rgb)
                    .write_to(&mut file, image::ImageFormat::Png)
                    .map_err(|error| format!("write {}: {error}", path.display()))?;
                Ok(())
            })();
            match saved {
                Ok(()) => {
                    eprintln!("native E2E GPU screenshot saved: {}", path.display());
                    scenario.capture_done = Some(label);
                }
                Err(reason) => scenario.failure = Some(reason),
            }
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_content_gate_rejects_all_black_capture() {
        // Arrange
        let black = image::RgbImage::new(40, 40);
        let mut colorful = black.clone();
        for pixel in colorful.pixels_mut() {
            pixel.0 = [12, 0, 0];
        }

        // Act
        let black_result = has_visible_content(&black);
        let color_result = has_visible_content(&colorful);

        // Assert
        assert!(!black_result);
        assert!(color_result);
    }
}
