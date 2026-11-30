//! Per-frame 界面缩放 setup: text styles and the sampling of the source UI art.
//!
//! The source art is pixel art: magnified it stays nearest-sampled (crisp),
//! as it always was. Below 100% 界面缩放 the art may be drawn smaller than
//! the source on screen, so it is minified linearly there, averaging thin
//! strokes and glyphs in the art instead of dropping them (the world zoom's
//! rule, design doc decisions 31 and 37). The GPU picks the magnification or
//! minification filter per draw from the art's own on-screen size, so one
//! option set serves every window size: resizing the browser never asks egui
//! for different options, which would decode and upload a second copy of
//! every UI texture, and full-plane sheets drawn at the base scale keep
//! nearest sampling when magnified. A player at 100% or above keeps nearest
//! sampling everywhere.
use std::sync::atomic::{AtomicBool, Ordering};

use bevy_egui::egui;

static SHRUNK: AtomicBool = AtomicBool::new(false);

/// The options UI art is loaded and painted with at 界面缩放 `ui_scale`. It
/// depends on the setting only, never on the window size.
pub fn texture_options(ui_scale: f32) -> egui::TextureOptions {
    if ui_scale < 1.0 {
        egui::TextureOptions {
            minification: egui::TextureFilter::Linear,
            ..egui::TextureOptions::NEAREST
        }
    } else {
        egui::TextureOptions::NEAREST
    }
}

/// Start one egui frame: the text styles and the art sampling follow the
/// in-game 界面缩放 factor (`None` before the game: the source size), and the
/// returned plane carries it for every view to place itself.
pub fn begin_frame(context: &egui::Context, plane: super::SourcePlane, ui_scale: Option<f32>) -> super::SourcePlane {
    let ui_scale = ui_scale.unwrap_or(1.0);
    crate::screen_ui::fonts::apply_text_styles(context, plane.scale * ui_scale);
    SHRUNK.store(ui_scale < 1.0, Ordering::Relaxed);
    plane.with_ui_scale(ui_scale)
}

/// The options every in-game UI image is loaded, painted and warmed with.
pub fn ui_texture_options() -> egui::TextureOptions {
    texture_options(if SHRUNK.load(Ordering::Relaxed) { 0.5 } else { 1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests that run `begin_frame` share its process-wide setting.
    static FRAMES: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// One frame of a `width`x`height` window at 界面缩放 `ui_scale` that
    /// paints `uri` the way every UI painter does; true once it is ready.
    fn paint_frame(context: &egui::Context, width: f32, height: f32, ui_scale: f32, uri: &str) -> bool {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))),
            ..Default::default()
        };
        context.begin_pass(input);
        let plane = super::super::SourcePlane::from_viewport(context.viewport_rect());
        begin_frame(context, plane, Some(ui_scale));
        let ready = matches!(
            context.try_load_texture(uri, ui_texture_options(), egui::load::SizeHint::default()),
            Ok(egui::load::TexturePoll::Ready { .. })
        );
        let _ = context.end_pass();
        ready
    }

    #[test]
    fn a_window_resize_sweep_at_eighty_percent_never_uploads_a_second_copy() {
        // Arrange: one decoded UI image, loaded once at 800x600.
        let _frames = FRAMES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let context = egui::Context::default();
        egui_extras::install_image_loaders(&context);
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 10, 10, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let uri = "bytes://sampling-sweep.png";
        context.include_bytes(uri, png);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !paint_frame(&context, 800.0, 600.0, 0.8, uri) {
            assert!(std::time::Instant::now() < deadline, "image never loaded");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let before = context.tex_manager().read().num_allocated();

        // Act: resize across 1 / 0.8 (letterbox 1.25) both ways.
        for (width, height) in [(1200.0, 900.0), (700.0, 525.0), (1000.0, 750.0), (1600.0, 1200.0), (640.0, 480.0)] {
            for _ in 0..3 {
                paint_frame(&context, width, height, 0.8, uri);
            }
        }

        // Assert
        assert_eq!(context.tex_manager().read().num_allocated(), before);
    }

    #[test]
    fn full_plane_sheets_keep_nearest_sampling_when_magnified() {
        for ui_scale in [0.7, 0.8, 0.9, 1.0, 1.1, 1.2] {
            // Arrange: a 1000x750 window (letterbox 1.25): full-plane sheets,
            // drawn at the base scale, are magnified, while at 70% the placed
            // windows are drawn below one screen pixel per source pixel.
            let _frames = FRAMES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let context = egui::Context::default();

            // Act
            paint_frame(&context, 1000.0, 750.0, ui_scale, "bytes://unused.png");
            let options = ui_texture_options();

            // Assert
            assert_eq!(options.magnification, egui::TextureFilter::Nearest, "{ui_scale}");
        }
    }

    #[test]
    fn the_source_size_and_above_keep_nearest_sampling() {
        for ui_scale in [1.0, 1.1, 1.2] {
            // Arrange / Act / Assert
            assert_eq!(texture_options(ui_scale), egui::TextureOptions::NEAREST, "{ui_scale}");
        }
    }

    #[test]
    fn below_the_source_size_art_is_minified_linearly_and_magnified_nearest() {
        for ui_scale in [0.7, 0.8, 0.9] {
            // Arrange / Act
            let options = texture_options(ui_scale);

            // Assert
            assert_eq!(options.minification, egui::TextureFilter::Linear, "{ui_scale}");
            assert_eq!(options.magnification, egui::TextureFilter::Nearest, "{ui_scale}");
        }
    }
}
