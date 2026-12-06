use xlqy_core::{select_frame, FrameSelection, Playback, Sprite as SpriteDescriptor};

pub mod compositing;

#[cfg(test)]
mod identity;
#[cfg(test)]
pub(crate) use identity::describe_all;

pub struct SheetFrame {
    pub url: String,
    pub rect: bevy::math::Rect,
}

// WebGL2 implementations used by supported desktop browsers expose at least
// this practical limit, while mobile/emulator GPUs (GLES3 / Virtio-GPU /
// downlevel WebGL2) may expose 4,096. `set_max_direct_atlas_side` updates this
// from `RenderDevice::limits().max_texture_dimension_2d` at render startup so
// larger source strips stay on the per-frame package crop instead of crashing
// `Device::create_texture`.
const MAX_DIRECT_ATLAS_SIDE: u32 = 8_192;
#[cfg(target_arch = "wasm32")]
const INITIAL_DIRECT_ATLAS_SIDE: u32 = 4_096;
#[cfg(not(target_arch = "wasm32"))]
const INITIAL_DIRECT_ATLAS_SIDE: u32 = MAX_DIRECT_ATLAS_SIDE;

static RUNTIME_MAX_DIRECT_ATLAS_SIDE: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(INITIAL_DIRECT_ATLAS_SIDE);

pub(crate) fn set_max_direct_atlas_side(gpu_limit: u32) {
    if gpu_limit > 0 {
        RUNTIME_MAX_DIRECT_ATLAS_SIDE.store(
            gpu_limit.min(MAX_DIRECT_ATLAS_SIDE),
            std::sync::atomic::Ordering::Relaxed,
        );
    }
}

pub(crate) fn max_direct_atlas_side() -> u32 {
    RUNTIME_MAX_DIRECT_ATLAS_SIDE.load(std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameGeometry {
    pub fw: f32,
    pub fh: f32,
    pub cx: f32,
    pub cy: f32,
    pub dirs: i64,
}

pub fn frame_geometry(descriptor: &SpriteDescriptor, action: Option<&str>) -> FrameGeometry {
    let action = action.and_then(|name| descriptor.actions.iter().find(|entry| entry.name == name));
    FrameGeometry {
        fw: action
            .filter(|entry| entry.fw > 0.0)
            .map_or(descriptor.fw, |entry| entry.fw),
        fh: action
            .filter(|entry| entry.fh > 0.0)
            .map_or(descriptor.fh, |entry| entry.fh),
        cx: action
            .filter(|entry| entry.fw > 0.0)
            .map_or(descriptor.cx, |entry| entry.cx),
        cy: action
            .filter(|entry| entry.fh > 0.0)
            .map_or(descriptor.cy, |entry| entry.cy),
        dirs: action
            .filter(|entry| entry.dirs > 0)
            .map_or(descriptor.dirs, |entry| entry.dirs),
    }
}

pub fn frame_url(
    descriptor: &SpriteDescriptor,
    direction: i64,
    action: Option<&str>,
    seconds: f64,
) -> Option<String> {
    frame_url_with_override(descriptor, direction, action, seconds, None)
}

pub fn frame_url_with_override(
    descriptor: &SpriteDescriptor,
    direction: i64,
    action: Option<&str>,
    seconds: f64,
    frame_override: Option<usize>,
) -> Option<String> {
    let geometry = frame_geometry(descriptor, action);
    if descriptor.frame_base.is_empty() || geometry.fw <= 0.0 || geometry.fh <= 0.0 {
        return None;
    }
    let action_descriptor =
        action.and_then(|name| descriptor.actions.iter().find(|a| a.name == name));
    let frames = action_descriptor
        .map_or(descriptor.frames, |a| a.frames)
        .max(1);
    let frame_ms = action_descriptor
        .map_or(descriptor.frame_ms, |a| a.frame_ms)
        .max(40) as u64;
    let frame = if let Some(frame) = frame_override {
        frame.min(frames.saturating_sub(1) as usize)
    } else {
        let FrameSelection::Active { frame, .. } = select_frame(
            (seconds * 1_000.0).max(0.0) as u64,
            frames as usize,
            frame_ms,
            Playback::Loop,
        ) else {
            return None;
        };
        frame
    };
    let frame_base = action_descriptor
        .filter(|entry| !entry.frame_base.is_empty())
        .map_or(descriptor.frame_base.as_str(), |entry| {
            entry.frame_base.as_str()
        });
    // Every target renders generated frames from package sheets through the
    // `xlqy` asset source; the game server has no sprite routes.
    crate::package_assets::generated_sprite_uri(
        frame_base,
        action,
        &descriptor.extra,
        u32::try_from(direction.rem_euclid(geometry.dirs.max(1))).ok()?,
        u32::try_from(frame).ok()?,
        u32::try_from(geometry.fw as i64).ok()?,
        u32::try_from(geometry.fh as i64).ok()?,
        u32::try_from(frames).ok()?,
        u32::try_from(geometry.dirs.max(1)).ok()?,
    )
}

/// Resolve one remote actor frame to its immutable package atlas and GPU crop.
/// Player paper dolls and mounts are composited per frame instead because
/// their equipment layers are assembled dynamically.
pub fn sheet_frame_with_override(
    descriptor: &SpriteDescriptor,
    direction: i64,
    action: Option<&str>,
    seconds: f64,
    frame_override: Option<usize>,
) -> Option<SheetFrame> {
    let geometry = frame_geometry(descriptor, action);
    if geometry.fw <= 0.0 || geometry.fh <= 0.0 {
        return None;
    }
    let action_descriptor =
        action.and_then(|name| descriptor.actions.iter().find(|entry| entry.name == name));
    let frames = action_descriptor
        .map_or(descriptor.frames, |entry| entry.frames)
        .max(1);
    let frame_ms = action_descriptor
        .map_or(descriptor.frame_ms, |entry| entry.frame_ms)
        .max(40) as u64;
    let frame = if let Some(frame) = frame_override {
        frame.min(frames.saturating_sub(1) as usize)
    } else {
        let FrameSelection::Active { frame, .. } = select_frame(
            (seconds * 1_000.0).max(0.0) as u64,
            frames as usize,
            frame_ms,
            Playback::Loop,
        ) else {
            return None;
        };
        frame
    };
    let frame_base = action_descriptor
        .filter(|entry| !entry.frame_base.is_empty())
        .map_or(descriptor.frame_base.as_str(), |entry| {
            entry.frame_base.as_str()
        });
    let route = frame_base
        .strip_prefix("sprite/")
        .or_else(|| frame_base.strip_prefix("/sprite/"))?;
    let (category, id) = route.split_once('/')?;
    if !matches!(category, "enemies" | "npcs" | "pets" | "summons")
        || id.is_empty()
        || !id.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return None;
    }
    // The `.png` extension picks the image loader directly; without it Bevy
    // falls back to type lookup and warns on every load.
    let url = format!("xlqy://sheet/{category}/{id}.png");
    let (sheet_width, sheet_height, cell_width, cell_height) = action_descriptor.map_or(
        (
            descriptor.sheet_width,
            descriptor.sheet_height,
            descriptor.cell_width,
            descriptor.cell_height,
        ),
        |entry| {
            (
                entry.sheet_width,
                entry.sheet_height,
                entry.cell_width,
                entry.cell_height,
            )
        },
    );
    let directions = u32::try_from(geometry.dirs.max(1)).ok()?;
    let frames = u32::try_from(frames).ok()?;
    let max_side = max_direct_atlas_side();
    if sheet_width == 0
        || sheet_height == 0
        || cell_width == 0
        || cell_height == 0
        || sheet_width > max_side
        || sheet_height > max_side
        || cell_width.checked_mul(frames) != Some(sheet_width)
        || cell_height.checked_mul(directions) != Some(sheet_height)
    {
        return None;
    }
    let direction = direction.rem_euclid(geometry.dirs.max(1)) as usize;
    let min = bevy::math::Vec2::new(
        frame as f32 * cell_width as f32,
        direction as f32 * cell_height as f32,
    );
    Some(SheetFrame {
        url,
        rect: bevy::math::Rect::from_corners(
            min,
            min + bevy::math::Vec2::new(cell_width as f32, cell_height as f32),
        ),
    })
}

#[cfg(test)]
mod tests;
