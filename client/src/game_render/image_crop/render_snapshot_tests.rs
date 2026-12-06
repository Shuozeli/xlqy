//! Render snapshots: a frame drawn whole and the same frame drawn cropped
//! must leave the same pixels on screen.
//!
//! A small software sprite rasterizer stands in for the GPU: quad from size
//! and anchor, pixel-centre coverage, bilinear sampling with clamp-to-edge
//! (the client's world sampler), straight-alpha "over" blending onto an
//! opaque background. Frames are drawn at fractional positions and scales.
//! The synthetic cases always run; with the private `assets/` checkout the
//! same comparison runs over real effect and map-object frames.

use std::path::PathBuf;

use bevy::asset::RenderAssetUsages;
use bevy::math::{Rect, Vec2};
use bevy::prelude::Image;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::geometry::{cropped, Placement};
use super::systems::crop_in_place;

struct Texture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Texture {
    fn texel(&self, x: i64, y: i64) -> [f32; 4] {
        let x = x.clamp(0, self.width as i64 - 1) as usize;
        let y = y.clamp(0, self.height as i64 - 1) as usize;
        let at = (y * self.width as usize + x) * 4;
        let px = &self.rgba[at..at + 4];
        [px[0] as f32, px[1] as f32, px[2] as f32, px[3] as f32].map(|c| c / 255.0)
    }

    /// Bilinear sample at texture pixel coordinates (texel centres at +0.5).
    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        let (fx, fy) = (x - 0.5, y - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let mix =
            |a: [f32; 4], b: [f32; 4], t: f32| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
        let top = mix(self.texel(x0, y0), self.texel(x0 + 1, y0), tx);
        let bottom = mix(self.texel(x0, y0 + 1), self.texel(x0 + 1, y0 + 1), tx);
        mix(top, bottom, ty)
    }
}

/// Draws `texture` as a sprite at `at` (world, y up) onto a `width` x
/// `height` screen whose top-left is world (0, 0); returns RGB per pixel.
fn render(
    texture: &Texture,
    placement: &Placement,
    at: Vec2,
    width: usize,
    height: usize,
) -> Vec<[f32; 3]> {
    let region = placement.rect.unwrap_or(Rect::new(
        0.0,
        0.0,
        texture.width as f32,
        texture.height as f32,
    ));
    let size = placement.size.unwrap_or(region.size());
    let left = at.x - (placement.anchor.x + 0.5) * size.x;
    let top = at.y + (0.5 - placement.anchor.y) * size.y;
    let background = [0.2f32, 0.4, 0.6];
    let mut screen = vec![background; width * height];
    if size.x <= 0.0 || size.y <= 0.0 {
        return screen;
    }
    for py in 0..height {
        for px in 0..width {
            let (wx, wy) = (px as f32 + 0.5, -(py as f32 + 0.5));
            let (u, v) = ((wx - left) / size.x, (top - wy) / size.y);
            if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                continue;
            }
            let [r, g, b, a] = texture.sample(
                region.min.x + u * region.width(),
                region.min.y + v * region.height(),
            );
            let pixel = &mut screen[py * width + px];
            let source = [r, g, b];
            *pixel = std::array::from_fn(|i| source[i] * a + pixel[i] * (1.0 - a));
        }
    }
    screen
}

fn image_of(texture: &Texture) -> Image {
    Image::new(
        Extent3d {
            width: texture.width,
            height: texture.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        texture.rgba.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Largest per-channel difference between the whole and the cropped frame.
fn whole_vs_cropped(texture: &Texture, placement: &Placement, at: Vec2) -> f32 {
    let mut image = image_of(texture);
    let Some(crop) = crop_in_place(&mut image) else {
        return 0.0; // Nothing to crop: the same texture is drawn.
    };
    let kept = Texture {
        width: crop.width,
        height: crop.height,
        rgba: image.data.unwrap(),
    };
    let size = placement
        .size
        .unwrap_or(Vec2::new(texture.width as f32, texture.height as f32));
    let (width, height) = ((size.x * 1.2) as usize + 8, (size.y * 1.2) as usize + 8);
    let whole = render(texture, placement, at, width, height);
    let part = render(&kept, &cropped(&crop, placement), at, width, height);
    whole
        .iter()
        .zip(&part)
        .flat_map(|(a, b)| (0..3).map(move |i| (a[i] - b[i]).abs()))
        .fold(0.0, f32::max)
}

/// A deterministic frame: a soft blob with a coloured, half-transparent
/// rim inside a mostly empty canvas (seeded LCG, no randomness at run time).
fn synthetic(width: u32, height: u32, seed: u64) -> Texture {
    let mut state = seed;
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as u32
    };
    let (cx, cy) = (
        next() % (width / 2) + width / 4,
        next() % (height / 2) + height / 4,
    );
    let radius = (width.min(height) / 6 + next() % 8) as f32;
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let d = ((x as f32 - cx as f32).powi(2) + (y as f32 - cy as f32).powi(2)).sqrt();
            if d < radius {
                let at = ((y * width + x) * 4) as usize;
                let alpha = if d > radius - 2.0 { 128 } else { 255 };
                rgba[at..at + 4].copy_from_slice(&[
                    (x * 7 % 256) as u8,
                    (y * 5 % 256) as u8,
                    (next() % 256) as u8,
                    alpha,
                ]);
            }
        }
    }
    Texture {
        width,
        height,
        rgba,
    }
}

const TOLERANCE: f32 = 1e-4;

#[test]
fn synthetic_frames_render_the_same_whole_and_cropped() {
    // Arrange: canvases, scales, anchors and sub-pixel positions as drawn in game.
    let cases = [
        (
            660,
            480,
            1.0,
            Vec2::new(300.0 / 660.0 - 0.5, 0.5 - 260.0 / 480.0),
            Vec2::new(400.25, -300.5),
        ),
        (
            320,
            240,
            1.37,
            Vec2::new(0.0, -0.25),
            Vec2::new(220.6, -170.3),
        ),
        (800, 800, 0.75, Vec2::ZERO, Vec2::new(310.4, -305.9)),
        (128, 96, 2.0, Vec2::new(-0.2, 0.1), Vec2::new(130.0, -110.0)),
    ];

    for (seed, (width, height, scale, anchor, at)) in cases.into_iter().enumerate() {
        let texture = synthetic(width, height, seed as u64 + 1);
        let placement = Placement {
            size: Some(Vec2::new(width as f32, height as f32) * scale),
            anchor,
            rect: None,
        };

        // Act
        let difference = whole_vs_cropped(&texture, &placement, at);

        // Assert
        assert!(
            difference <= TOLERANCE,
            "{width}x{height} at {scale}x: {difference}"
        );
    }
}

#[test]
fn a_sub_rect_renders_the_same_whole_and_cropped() {
    // Arrange: an atlas-style rect crossing the visible box.
    let texture = synthetic(400, 300, 9);
    let placement = Placement {
        size: Some(Vec2::new(150.0, 120.0) * 1.5),
        anchor: Vec2::new(0.1, -0.3),
        rect: Some(Rect::new(120.0, 80.0, 270.0, 200.0)),
    };

    // Act
    let difference = whole_vs_cropped(&texture, &placement, Vec2::new(180.3, -150.7));

    // Assert
    assert!(difference <= TOLERANCE, "{difference}");
}

/// Up to `limit` PNG frames under `assets/<directory>`, in name order.
fn checkout_frames(directory: &str, limit: usize) -> Vec<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../assets")
        .join(directory);
    let mut found = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                stack.push(path);
            } else if path.to_string_lossy().ends_with("_f000.png") {
                found.push(path);
            }
        }
    }
    found.sort();
    let step = (found.len() / limit.max(1)).max(1);
    found.into_iter().step_by(step).take(limit).collect()
}

#[test]
fn checkout_effect_and_map_frames_render_the_same_whole_and_cropped() {
    // Arrange: real frames from the private art checkout (skipped without it).
    let frames: Vec<PathBuf> = ["skills", "img"]
        .iter()
        .flat_map(|dir| checkout_frames(dir, 12))
        .collect();
    if frames.is_empty() {
        assert!(
            std::env::var_os("XLQY_REQUIRE_PRIVATE_INPUTS").is_none(),
            "assets/ checkout missing"
        );
        return;
    }

    for path in frames {
        let decoded = image::open(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
            .to_rgba8();
        let texture = Texture {
            width: decoded.width(),
            height: decoded.height(),
            rgba: decoded.into_raw(),
        };
        let placement = Placement {
            size: Some(Vec2::new(texture.width as f32, texture.height as f32) * 1.25),
            anchor: Vec2::new(0.05, -0.1),
            rect: None,
        };

        // Act
        let difference = whole_vs_cropped(
            &texture,
            &placement,
            Vec2::new(
                texture.width as f32 * 0.6 + 0.3,
                -(texture.height as f32 * 0.6) - 0.4,
            ),
        );

        // Assert
        assert!(difference <= TOLERANCE, "{}: {difference}", path.display());
    }
}
