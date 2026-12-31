use std::cell::RefCell;

use xlqy_core::system_settings::ArtSet;
use xlqy_core::{select_frame, FrameSelection, Playback, Sprite as SpriteDescriptor};

use crate::runtime_config::art_set::{self, CutCell};
use crate::runtime_config::memo::Memo;

pub mod compositing;
pub(super) mod gpu_limit;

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

fn frame_base<'a>(descriptor: &'a SpriteDescriptor, action: Option<&str>) -> &'a str {
    action
        .and_then(|name| descriptor.actions.iter().find(|entry| entry.name == name))
        .filter(|entry| !entry.frame_base.is_empty())
        .map_or(descriptor.frame_base.as_str(), |entry| {
            entry.frame_base.as_str()
        })
}

/// The cut of the enlarged sheet that `action` is drawn from, while 界面图片
/// 高清 is shown and there is one.
fn enlarged_cell(descriptor: &SpriteDescriptor, action: Option<&str>) -> Option<CutCell> {
    let base = frame_base(descriptor, action);
    let route = base
        .strip_prefix('/')
        .unwrap_or(base)
        .strip_prefix("sprite/")?;
    let (category, id) = route.split_once('/')?;
    art_set::enlarged_cell(&format!("{category}/sheets/{id}.png"), art_set::shown())
}

/// The part of a frame that its picture holds: the whole frame, or what the
/// enlarged sheet keeps of it, with the feet at the same place.
pub fn drawn_geometry(descriptor: &SpriteDescriptor, action: Option<&str>) -> FrameGeometry {
    let whole = frame_geometry(descriptor, action);
    match enlarged_cell(descriptor, action) {
        Some(cut) => cut_geometry(whole, cut),
        None => whole,
    }
}

/// The memory of one frame as it is loaded now; the clear border that is not
/// kept counts too.
pub(crate) fn frame_bytes(descriptor: &SpriteDescriptor, action: Option<&str>) -> u64 {
    let Some(cut) = enlarged_cell(descriptor, action) else {
        let whole = frame_geometry(descriptor, action);
        return whole.fw as u64 * whole.fh as u64 * 4;
    };
    let pixels = u64::from(cut.size[0]) * u64::from(cut.size[1]);
    if cut.blocks(art_set::look()) {
        pixels
    } else {
        pixels * 4
    }
}

fn cut_geometry(whole: FrameGeometry, cut: CutCell) -> FrameGeometry {
    let [x, y, width, height] = cut.kept.map(|side| side as f32);
    FrameGeometry {
        fw: width,
        fh: height,
        cx: whole.cx - x,
        cy: whole.cy - y,
        dirs: whole.dirs,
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
    let drawn = NamedFrame {
        descriptor,
        action,
        direction: u32::try_from(direction.rem_euclid(geometry.dirs.max(1))).ok()?,
        frame: u32::try_from(frame).ok()?,
        size: [
            u32::try_from(geometry.fw as i64).ok()?,
            u32::try_from(geometry.fh as i64).ok()?,
        ],
        grid: [
            u32::try_from(frames).ok()?,
            u32::try_from(geometry.dirs.max(1)).ok()?,
        ],
    };
    NAMES.with(|names| {
        let (question, known) = &mut *names.borrow_mut();
        drawn.write(question);
        known.get_or(question, || drawn.url())
    })
}

/// Names kept: all frames that the actors of a full screen play.
const KNOWN_NAMES: usize = 16_384;

thread_local! {
    /// The addresses of frames by what they are made of (`NamedFrame::write`,
    /// whose buffer is the first part): each actor asks for its own, and the
    /// local one for all it may need soon, on every drawn frame.
    static NAMES: RefCell<(Vec<u8>, Memo<Option<String>>)> =
        RefCell::new((Vec::new(), Memo::new(KNOWN_NAMES)));
}

/// One frame of an actor, and all that its address is made of.
struct NamedFrame<'a> {
    descriptor: &'a SpriteDescriptor,
    action: Option<&'a str>,
    direction: u32,
    frame: u32,
    size: [u32; 2],
    grid: [u32; 2],
}

impl NamedFrame<'_> {
    fn write(&self, question: &mut Vec<u8>) {
        question.clear();
        let look = art_set::look();
        question.extend([
            u8::from(look.set == ArtSet::Enlarged),
            u8::from(look.blocks),
            u8::from(self.action.is_some()),
        ]);
        let [width, height] = self.size;
        let [columns, rows] = self.grid;
        for number in [self.direction, self.frame, width, height, columns, rows] {
            question.extend(number.to_le_bytes());
        }
        let base = frame_base(self.descriptor, self.action);
        for text in [
            base,
            self.action.unwrap_or_default(),
            &self.descriptor.extra,
        ] {
            question.extend((text.len() as u32).to_le_bytes());
            question.extend(text.as_bytes());
        }
    }

    fn url(&self) -> Option<String> {
        let Self {
            descriptor, action, ..
        } = *self;
        // Every target renders generated frames from package sheets through the
        // `xlqy` asset source; the game server has no sprite routes.
        let uri = match art_set::shown() {
            ArtSet::Enlarged => crate::package_assets::enlarged_layers_uri,
            ArtSet::Original => crate::package_assets::generated_sprite_uri,
        };
        let url = uri(
            frame_base(descriptor, action),
            action,
            &descriptor.extra,
            self.direction,
            self.frame,
            self.size[0],
            self.size[1],
            self.grid[0],
            self.grid[1],
        )?;
        let Some(cut) = enlarged_cell(descriptor, action) else {
            return Some(url);
        };
        if cut.blocks(art_set::look()) {
            crate::package_assets::block_sprite_uri(&url)
        } else {
            crate::package_assets::enlarged_sprite_uri(&url, cut.split)
        }
    }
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
    let base = frame_base(descriptor, action);
    let route = base
        .strip_prefix('/')
        .unwrap_or(base)
        .strip_prefix("sprite/")?;
    let (category, id) = route.split_once('/')?;
    if !matches!(category, "enemies" | "npcs" | "pets" | "summons")
        || id.is_empty()
        || !id.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return None;
    }
    // The `.png` extension picks the image loader directly; without it Bevy
    // falls back to type lookup and warns on every load.
    let mut url = format!("xlqy://sheet/{category}/{id}.png");
    let (mut sheet_width, mut sheet_height, mut cell_width, mut cell_height) = action_descriptor
        .map_or(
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
    let mut directions = u32::try_from(geometry.dirs.max(1)).ok()?;
    let mut direction = direction.rem_euclid(geometry.dirs.max(1)) as usize;
    let frames = u32::try_from(frames).ok()?;
    if let Some(cut) = enlarged_cell(descriptor, action) {
        if cut.blocks(art_set::look()) {
            return None; // Each frame is a texture of its own.
        }
        url = format!("xlqy://sheet/hd/{category}/{id}.png");
        if cut.split {
            url = format!("xlqy://sheet/hd/{category}/{id}_{direction}.png");
            (direction, directions) = (0, 1);
        }
        [cell_width, cell_height] = cut.size;
        (sheet_width, sheet_height) = (cell_width * frames, cell_height * directions);
    }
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
