//! Skill-effect frames trimmed to their opaque pixels (VRAM experiment).
//!
//! Effect frames are large canvases (often 660 x 480) that are mostly
//! transparent. Before a frame's first upload it is cropped to the bounding
//! box of its visible pixels, and the sprite keeps its source size and centre
//! point through `trimmed_sprite`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use bevy::asset::AssetEvent;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::sprite::Anchor;

/// Where the kept pixels sat in the source canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Trim {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub full_width: u32,
    pub full_height: u32,
}

/// Trimmed effect frames by image id (written before upload, read by the
/// effect painter).
static TRIMS: LazyLock<Mutex<HashMap<AssetId<Image>, Trim>>> = LazyLock::new(Default::default);

/// Experiment estimate: per group, (full bytes, opaque-box bytes) of
/// generated actor frames, measured at upload but not cropped.
pub(crate) static ESTIMATES: LazyLock<Mutex<HashMap<String, (u64, u64)>>> =
    LazyLock::new(Default::default);

fn estimate(path: &str, image: &Image) {
    let Some(rest) = path.split("generated/").nth(1) else {
        return;
    };
    let group = rest.split('/').take(2).collect::<Vec<_>>().join("/");
    let descriptor = &image.texture_descriptor;
    let (w, h) = (descriptor.size.width, descriptor.size.height);
    let Some(data) = image.data.as_ref() else {
        return;
    };
    let kept =
        opaque_bounds(data, w, h).map_or(0, |(_, _, bw, bh)| u64::from(bw) * u64::from(bh) * 4);
    let mut estimates = ESTIMATES.lock().unwrap();
    let entry = estimates.entry(group).or_default();
    entry.0 += u64::from(w) * u64::from(h) * 4;
    entry.1 += kept;
}

pub(crate) fn trim_of(id: AssetId<Image>) -> Option<Trim> {
    TRIMS.lock().unwrap().get(&id).copied()
}

/// The bounding box `(x, y, width, height)` of RGBA8 pixels with any alpha;
/// `None` for a fully transparent image.
pub(crate) fn opaque_bounds(data: &[u8], width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = (width as usize, height as usize);
    if data.len() < w * h * 4 {
        return None;
    }
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0usize, 0usize);
    for y in 0..h {
        let row = &data[y * w * 4..(y + 1) * w * 4];
        for x in 0..w {
            if row[x * 4 + 3] != 0 {
                left = left.min(x);
                right = right.max(x + 1);
                top = top.min(y);
                bottom = bottom.max(y + 1);
            }
        }
    }
    (right > left).then(|| {
        (
            left as u32,
            top as u32,
            (right - left) as u32,
            (bottom - top) as u32,
        )
    })
}

/// `bounds` grown by one transparent pixel on each side (inside the canvas),
/// so filtering at the crop's edge blends with transparency as before.
pub(crate) fn padded(
    bounds: (u32, u32, u32, u32),
    full_width: u32,
    full_height: u32,
) -> (u32, u32, u32, u32) {
    let (x, y, width, height) = bounds;
    let left = x.saturating_sub(1);
    let top = y.saturating_sub(1);
    let right = (x + width + 1).min(full_width);
    let bottom = (y + height + 1).min(full_height);
    (left, top, right - left, bottom - top)
}

/// The size and anchor that draw the trimmed pixels exactly where the full
/// canvas of `size` anchored at `anchor` would have drawn them.
pub(crate) fn trimmed_sprite(trim: &Trim, size: Vec2, anchor: Anchor) -> (Vec2, Anchor) {
    let scale_x = size.x / trim.full_width as f32;
    let scale_y = size.y / trim.full_height as f32;
    // The anchor point in source canvas pixels (y down).
    let pivot_x = (anchor.0.x + 0.5) * trim.full_width as f32;
    let pivot_y = (0.5 - anchor.0.y) * trim.full_height as f32;
    let (width, height) = (trim.width as f32, trim.height as f32);
    (
        Vec2::new(width * scale_x, height * scale_y),
        Anchor(Vec2::new(
            (pivot_x - trim.x as f32) / width - 0.5,
            0.5 - (pivot_y - trim.y as f32) / height,
        )),
    )
}

/// `XLQY_NATIVE_TRIM_EFFECTS=0` keeps full canvases (A/B measurement).
fn trimming_enabled() -> bool {
    static ENABLED: LazyLock<bool> =
        LazyLock::new(|| std::env::var("XLQY_NATIVE_TRIM_EFFECTS").as_deref() != Ok("0"));
    *ENABLED
}

fn is_effect_frame(path: &str) -> bool {
    path.contains("/assets/skills/")
}

/// Runs after `AssetEventSystems` in `PostUpdate`: an image added this frame
/// still holds its pixels until the render world extracts it.
pub(crate) fn trim_effect_frames(
    mut events: MessageReader<AssetEvent<Image>>,
    mut images: ResMut<Assets<Image>>,
    server: Res<AssetServer>,
) {
    let mut trims = TRIMS.lock().unwrap();
    for event in events.read() {
        let AssetEvent::Added { id } = *event else {
            continue;
        };
        if trims.contains_key(&id) {
            continue;
        }
        let Some(path) = server.get_path(id) else {
            continue;
        };
        let path = path.to_string();
        if path.contains("generated/") {
            if let Some(image) = images.get(id) {
                estimate(&path, image);
            }
            continue;
        }
        if !is_effect_frame(&path) || !trimming_enabled() {
            continue;
        }
        let Some(image) = images.get_mut_untracked(id) else {
            continue;
        };
        let descriptor = &image.texture_descriptor;
        let rgba8 = matches!(
            descriptor.format,
            TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm
        );
        if !rgba8 || descriptor.mip_level_count != 1 || descriptor.size.depth_or_array_layers != 1 {
            continue;
        }
        let (full_width, full_height) = (descriptor.size.width, descriptor.size.height);
        let Some(data) = image.data.as_ref() else {
            continue;
        };
        let (x, y, width, height) = opaque_bounds(data, full_width, full_height)
            .map_or((0, 0, 1, 1), |bounds| {
                padded(bounds, full_width, full_height)
            });
        if u64::from(width) * u64::from(height) * 10
            > u64::from(full_width) * u64::from(full_height) * 9
        {
            continue; // Less than 10% to gain.
        }
        let stride = full_width as usize * 4;
        let mut kept = Vec::with_capacity(width as usize * height as usize * 4);
        for row in y..y + height {
            let start = row as usize * stride + x as usize * 4;
            kept.extend_from_slice(&data[start..start + width as usize * 4]);
        }
        image.data = Some(kept);
        image.texture_descriptor.size = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        trims.insert(
            id,
            Trim {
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
