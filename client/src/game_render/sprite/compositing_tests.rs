use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bevy::asset::RenderAssetUsages;
use bevy::camera::{CompositingSpace, Hdr, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::render::view::Msaa;

use super::world_camera;
use crate::runtime_config::world_compositing::WorldCompositing;

#[test]
fn world_camera_composites_in_source_gamma_space() {
    // Arrange
    let mut world = World::new();

    // Act
    let camera = world.spawn(world_camera()).id();

    // Assert
    let camera = world.entity(camera);
    assert_eq!(
        camera.get::<CompositingSpace>(),
        Some(&CompositingSpace::Srgb)
    );
    assert!(camera.contains::<Hdr>());
    assert!(camera.contains::<Camera2d>());
    assert_eq!(camera.get::<Msaa>(), Some(&Msaa::Off));
}

#[test]
fn without_a_render_adapter_the_world_falls_back_to_one_linear_camera() {
    // Arrange
    let mut app = App::new();
    app.add_plugins(super::CompositingPlugin);

    // Act
    app.update();

    // Assert
    let world = app.world_mut();
    let rows: Vec<_> = world
        .query::<(
            &WorldCompositing,
            Option<&CompositingSpace>,
            Has<Hdr>,
            Has<Camera2d>,
        )>()
        .iter(world)
        .map(|(path, space, hdr, camera)| (*path, space.copied(), hdr, camera))
        .collect();
    assert_eq!(
        rows,
        vec![(WorldCompositing::LinearFallback, None, false, true)]
    );
}

// ---------------------------------------------------------------------------
// GPU render of real effect frames against the source `GmDrawImageAlpha`.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum CameraSetup {
    /// Bevy's default `Camera2d` (linear-light blending), the client before
    /// the world camera composited in gamma space.
    DefaultLinear,
    /// The production world camera.
    Production,
}

const DARK: [u8; 3] = [24, 32, 20];
const BRIGHT: [u8; 3] = [200, 196, 176];

struct Frame {
    label: &'static str,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// First frame of `stage` of skill `id`, resolved through the packaged
/// skills manifest (a build-input declaration, read here by a test only).
fn effect_frame(label: &'static str, id: &str, stage: &str, index: usize) -> Frame {
    let manifest = std::fs::read(repo().join("assets/skills/manifest.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
    let skill = manifest["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|skill| skill["id"] == id)
        .unwrap_or_else(|| panic!("{id} is declared"));
    let url = skill["images"][stage]["frames"][index]["url"]
        .as_str()
        .unwrap();
    let path = repo()
        .join("assets")
        .join(url.strip_prefix("/static/").expect("static asset url"));
    let image = image::open(&path)
        .unwrap_or_else(|error| panic!("{}: {error} (run git lfs checkout)", path.display()))
        .to_rgba8();
    Frame {
        label,
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    }
}

/// `GmDrawImageAlpha`: copy at alpha >= 0xC0, else blend the stored
/// gamma-encoded colour at `(alpha >> 3) / 32`.
fn source_composite(src: &[u8], alpha: u8, ground: [u8; 3]) -> [f32; 3] {
    let weight = match alpha {
        0 => 0.0,
        192.. => 1.0,
        _ => f32::from(alpha >> 3) / 32.0,
    };
    std::array::from_fn(|c| f32::from(src[c]) * weight + f32::from(ground[c]) * (1.0 - weight))
}

fn render(setup: CameraSetup, frame: &Frame, ground: [u8; 3]) -> Vec<u8> {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .build()
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>()
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: bevy::window::ExitCondition::DontExit,
                close_when_requested: false,
                ..default()
            }),
    );
    app.finish();
    app.cleanup();
    let size = Extent3d {
        width: frame.width,
        height: frame.height,
        depth_or_array_layers: 1,
    };
    let world = app.world_mut();
    let target = world
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            frame.width,
            frame.height,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    let effect = world.resource_mut::<Assets<Image>>().add(Image::new(
        size,
        TextureDimension::D2,
        frame.rgba.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ));
    let render_target = RenderTarget::Image(target.clone().into());
    match setup {
        CameraSetup::DefaultLinear => world.spawn((Camera2d, render_target)),
        CameraSetup::Production => world.spawn((world_camera(), render_target)),
    };
    let ground = Color::srgb_u8(ground[0], ground[1], ground[2]);
    let full = Vec2::new(frame.width as f32, frame.height as f32);
    world.spawn((
        Sprite::from_color(ground, full),
        Transform::from_xyz(0.0, 0.0, 0.0),
    ));
    world.spawn((
        Sprite {
            image: effect,
            custom_size: Some(full),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, 1.0),
    ));
    let captured = Arc::new(Mutex::new(None::<Vec<u8>>));
    for update in 0..240 {
        app.update();
        if update == 8 {
            let slot = captured.clone();
            app.world_mut()
                .spawn(Screenshot::image(target.clone()))
                .observe(move |shot: On<ScreenshotCaptured>| {
                    *slot.lock().unwrap() = shot.image.data.clone();
                });
        }
        if let Some(pixels) = captured.lock().unwrap().take() {
            return pixels;
        }
    }
    panic!("no GPU screenshot of {}", frame.label);
}

#[derive(Debug, Default)]
struct HaloStats {
    halo_pixels: usize,
    /// Mean luminance above the source composite over the glow pixels.
    mean_excess: f32,
    /// Glow pixels at least 16/255 brighter than the source composite.
    overbright: usize,
    /// Glow pixels at least 40/255 brighter than the bare ground.
    lit: usize,
    /// Near-white pixels (every channel > 230) anywhere in the frame.
    near_white: usize,
    /// Largest channel error on fully opaque (>= 0xC0) pixels.
    opaque_max_error: f32,
    /// Largest channel error on glow pixels against a gamma-space blend at
    /// the PNG's own alpha (`alpha / 255`).
    gamma_blend_max_error: f32,
}

fn luminance(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn halo_stats(frame: &Frame, ground: [u8; 3], pixels: &[u8]) -> HaloStats {
    let mut stats = HaloStats::default();
    let ground_luma = luminance(ground.map(f32::from));
    let mut excess = 0.0;
    for (src, out) in frame.rgba.chunks_exact(4).zip(pixels.chunks_exact(4)) {
        let out = [out[0], out[1], out[2]].map(f32::from);
        if out.iter().all(|&channel| channel > 230.0) {
            stats.near_white += 1;
        }
        let alpha = src[3];
        let expected = source_composite(src, alpha, ground);
        if alpha >= 192 {
            let error = (0..3)
                .map(|c| (out[c] - expected[c]).abs())
                .fold(0.0, f32::max);
            stats.opaque_max_error = stats.opaque_max_error.max(error);
        } else if alpha > 0 {
            stats.halo_pixels += 1;
            let weight = f32::from(alpha) / 255.0;
            let gamma_error = (0..3)
                .map(|c| {
                    let blend = f32::from(src[c]) * weight + f32::from(ground[c]) * (1.0 - weight);
                    (out[c] - blend).abs()
                })
                .fold(0.0, f32::max);
            stats.gamma_blend_max_error = stats.gamma_blend_max_error.max(gamma_error);
            let delta = luminance(out) - luminance(expected);
            excess += delta;
            if delta >= 16.0 {
                stats.overbright += 1;
            }
            if luminance(out) - ground_luma >= 40.0 {
                stats.lit += 1;
            }
        }
    }
    stats.mean_excess = excess / stats.halo_pixels.max(1) as f32;
    stats
}

fn source_stats(frame: &Frame, ground: [u8; 3]) -> HaloStats {
    let pixels: Vec<u8> = frame
        .rgba
        .chunks_exact(4)
        .flat_map(|src| {
            let [r, g, b] = source_composite(src, src[3], ground).map(|c| c.round() as u8);
            [r, g, b, 255]
        })
        .collect();
    halo_stats(frame, ground, &pixels)
}

/// Renders the reported effects (儒家 buff ring, 道家 orbiting swords) and an
/// ordinary fire explosion through the real Bevy sprite pipeline and
/// compares every glow pixel with the source compositing rule.
///
/// `cargo test --release --bin xlqy-bevy compositing -- --ignored --nocapture`
#[test]
#[ignore = "needs a GPU adapter and the LFS effect frames"]
fn effect_glow_matches_source_gamma_composite_on_the_gpu() {
    // Arrange
    let frames = [
        effect_frame("ru/ice/008 ice-shield buff", "儒家/冰系/008", "fly", 0),
        effect_frame("ru/fire/004 fire-shield buff", "儒家/火系/004", "fly", 0),
        effect_frame("dao/sword/009 orbiting swords", "道家/剑术/009", "fly", 0),
        effect_frame(
            "ru/fire/001 fireball explode",
            "儒家/火系/001",
            "explode",
            3,
        ),
    ];
    let mut rows = Vec::new();

    // Act
    for frame in &frames {
        for (ground_name, ground) in [("dark", DARK), ("bright", BRIGHT)] {
            let before = halo_stats(
                frame,
                ground,
                &render(CameraSetup::DefaultLinear, frame, ground),
            );
            let after = halo_stats(
                frame,
                ground,
                &render(CameraSetup::Production, frame, ground),
            );
            let source = source_stats(frame, ground);
            println!(
                "{:<32} {ground_name:<6} halo={:>6} | source lit={:>6} white={:>4} | before excess={:>+6.1} overbright={:>6} lit={:>6} white={:>4} opaqueErr={:>3} | after excess={:>+6.1} overbright={:>6} lit={:>6} white={:>4} opaqueErr={:>3} gammaErr={:>3}",
                frame.label,
                before.halo_pixels,
                source.lit,
                source.near_white,
                before.mean_excess,
                before.overbright,
                before.lit,
                before.near_white,
                before.opaque_max_error,
                after.mean_excess,
                after.overbright,
                after.lit,
                after.near_white,
                after.opaque_max_error,
                after.gamma_blend_max_error,
            );
            rows.push((frame.label, ground_name, before, after, source));
        }
    }

    // Assert
    for (label, ground, before, after, source) in rows {
        // Opaque runs are copied unchanged in every setup.
        assert!(after.opaque_max_error <= 2.0, "{label}/{ground}: {after:?}");
        // The GPU now blends exactly in gamma space...
        assert!(
            after.gamma_blend_max_error <= 2.0,
            "{label}/{ground}: {after:?}"
        );
        // ...so the glow differs from the source only by the 8-bit PNG alpha
        // (`(8a + 7) / 255` against `a / 32`: +7/255 at most), never by a
        // compositing-space brightening.
        assert!(
            after.mean_excess.abs() <= 6.0,
            "{label}/{ground}: {after:?}"
        );
        assert_eq!(after.overbright, 0, "{label}/{ground}: {after:?}");
        assert_eq!(
            after.near_white, source.near_white,
            "{label}/{ground}: {after:?}"
        );
        if ground == "dark" {
            // The linear-light default lit the glow far beyond the source.
            assert!(
                before.mean_excess > 3.0 * after.mean_excess.max(1.0),
                "{label}: {before:?}"
            );
            assert!(before.overbright > after.overbright, "{label}: {before:?}");
            assert!(
                before.lit > after.lit && after.lit >= source.lit,
                "{label}: {after:?}"
            );
        }
    }
}
