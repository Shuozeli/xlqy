//! Queryless, package-local actor frame identities and rendering.
//!
//! These identities are derived from the existing source-qualified sprite
//! sheet ID. They do not replace that ID in a snapshot or asset declaration.

mod appearance;
mod crop;
mod layers;
pub mod mount;
pub mod player;
pub mod raw;
mod scanline;
mod sheet;

use std::fmt;

use super::reference::whole_sheet_id;
use super::{ActorCategory, AssetError, AssetReference, PackageRead};

pub use appearance::parse_equipment_appearance;
pub use sheet::{declared_rgba_bytes, DecodedSheet, MAX_CACHED_SHEET_BYTES};
#[cfg(target_arch = "wasm32")]
pub use sheet::SheetDecoder;

const PREFIX: &str = "xlqy://generated/sprite/";
const MAX_LOGICAL_SIDE: u32 = 4096; // Same limit as the retired server /sprite route.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    InvalidKey,
    InvalidGeometry,
    Asset(AssetError),
    Decode(String),
    OutOfRange,
    #[cfg_attr(not(test), allow(dead_code))]
    Encode(String),
}

impl fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKey => formatter.write_str("invalid packaged sprite frame key"),
            Self::InvalidGeometry => formatter.write_str("invalid packaged sprite frame geometry"),
            Self::Asset(error) => write!(formatter, "{error}"),
            Self::Decode(error) => write!(formatter, "sprite atlas decode failed: {error}"),
            Self::OutOfRange => formatter.write_str("sprite frame outside atlas"),
            Self::Encode(error) => write!(formatter, "sprite frame PNG encode failed: {error}"),
        }
    }
}

impl std::error::Error for FrameError {}

impl From<AssetError> for FrameError {
    fn from(error: AssetError) -> Self {
        Self::Asset(error)
    }
}

/// Which copy of a sheet a frame is taken from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SheetCopy {
    Original,
    /// The enlarged WebP (`EnlargedActorSheet`).
    Enlarged,
    /// Its block pictures (`BlockSheet`).
    Blocks,
}

impl SheetCopy {
    const ALL: [Self; 3] =
        [Self::Enlarged, Self::Blocks, Self::Original];

    fn prefix(self) -> &'static str {
        match self {
            Self::Original => "",
            Self::Enlarged => "hd/",
            Self::Blocks => super::blocks::FOLDER,
        }
    }
}

/// A frame in a source-qualified enemy/NPC/pet/summon atlas.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpriteFrameKey {
    category: ActorCategory,
    id: String,
    direction: u32,
    frame: u32,
    logical_width: u32,
    logical_height: u32,
    columns: u32,
    rows: u32,
    copy: SheetCopy,
}

impl SpriteFrameKey {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        category: &str,
        id: &str,
        direction: u32,
        frame: u32,
        logical_width: u32,
        logical_height: u32,
        columns: u32,
        rows: u32,
    ) -> Result<Self, FrameError> {
        let category = match category {
            "enemies" => ActorCategory::Enemy,
            "npcs" => ActorCategory::Npc,
            "pets" => ActorCategory::Pet,
            "summons" => ActorCategory::Summon,
            _ => return Err(FrameError::InvalidKey),
        };
        if id.is_empty() || id.len() > 64 || !id.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Err(FrameError::InvalidKey);
        }
        if logical_width == 0
            || logical_height == 0
            || logical_width > MAX_LOGICAL_SIDE
            || logical_height > MAX_LOGICAL_SIDE
        {
            return Err(FrameError::InvalidGeometry);
        }
        Ok(Self {
            category,
            id: id.to_owned(),
            direction,
            frame,
            logical_width,
            logical_height,
            columns,
            rows,
            copy: SheetCopy::Original,
        })
    }

    /// The same frame of the enlarged copy of the sheet; its cells are cut
    /// (`runtime_config::art_set::enlarged_cell`). `split`: each direction is
    /// a sheet of its own with one row.
    pub fn enlarged(mut self, split: bool) -> Self {
        self.copy = SheetCopy::Enlarged;
        if split {
            self.id = format!("{}_{}", self.id, self.direction);
            (self.direction, self.rows) = (0, 1);
        }
        self
    }

    /// The same frame from the block pictures of the sheet.
    pub fn in_blocks(mut self) -> Self {
        self.copy = SheetCopy::Blocks;
        self
    }

    /// The column and row of this frame in its block pictures; `None` when it
    /// is cut from a sheet.
    pub fn block_cell(&self) -> Option<(u32, u32)> {
        (self.copy == SheetCopy::Blocks).then_some((self.frame, self.direction))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_source_base(
        frame_base: &str,
        direction: u32,
        frame: u32,
        logical_width: u32,
        logical_height: u32,
        columns: u32,
        rows: u32,
    ) -> Result<Self, FrameError> {
        let route = frame_base
            .strip_prefix("sprite/")
            .or_else(|| frame_base.strip_prefix("/sprite/"))
            .ok_or(FrameError::InvalidKey)?;
        let (category, id) = route.split_once('/').ok_or(FrameError::InvalidKey)?;
        Self::new(
            category,
            id,
            direction,
            frame,
            logical_width,
            logical_height,
            columns,
            rows,
        )
    }

    pub fn parse(uri: &str) -> Result<Self, FrameError> {
        let path = uri.strip_prefix(PREFIX).ok_or(FrameError::InvalidKey)?;
        let (copy, path) = SheetCopy::ALL
            .into_iter()
            .find_map(|copy| Some((copy, path.strip_prefix(copy.prefix())?)))
            .ok_or(FrameError::InvalidKey)?;
        let parts = path.split('/').collect::<Vec<_>>();
        let [category, id, direction, frame, width, height, columns, rows] = parts.as_slice()
        else {
            return Err(FrameError::InvalidKey);
        };
        let rows = rows.strip_suffix(".png").ok_or(FrameError::InvalidKey)?;
        let whole = if copy == SheetCopy::Enlarged { whole_sheet_id(id) } else { id };
        let mut key = Self::new(
            category,
            whole,
            decimal(direction)?,
            decimal(frame)?,
            decimal(width)?,
            decimal(height)?,
            decimal(columns)?,
            decimal(rows)?,
        )?;
        key.id = (*id).to_owned();
        key.copy = copy;
        Ok(key)
    }

    pub fn uri(&self) -> String {
        let category = match self.category {
            ActorCategory::Enemy => "enemies",
            ActorCategory::Npc => "npcs",
            ActorCategory::Pet => "pets",
            ActorCategory::Summon => "summons",
        };
        format!(
            "{PREFIX}{}{category}/{}/{}/{}/{}/{}/{}/{}.png",
            self.copy.prefix(),
            self.id,
            self.direction,
            self.frame,
            self.logical_width,
            self.logical_height,
            self.columns,
            self.rows,
        )
    }

    /// The one immutable atlas this frame is cropped from.
    pub fn sheet_reference(&self) -> AssetReference<'_> {
        match self.copy {
            SheetCopy::Original => AssetReference::ActorSheet(self.category, &self.id),
            SheetCopy::Enlarged => AssetReference::EnlargedActorSheet(self.category, &self.id),
            SheetCopy::Blocks => AssetReference::BlockSheet(self.category, &self.id),
        }
    }

    pub fn render_rgba(&self, package: &dyn PackageRead) -> Result<image::RgbaImage, FrameError> {
        crop::render_rgba(package, self)
    }

    #[cfg(test)]
    pub fn render_png(&self, package: &dyn PackageRead) -> Result<Vec<u8>, FrameError> {
        encode_png(self.render_rgba(package)?).map_err(FrameError::Encode)
    }
}

/// PNG bytes of a composed frame, for callers that need a file format.
#[cfg(test)]
pub(crate) fn encode_png(image: image::RgbaImage) -> Result<Vec<u8>, String> {
    let mut output = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut output, image::ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    Ok(output.into_inner())
}

fn decimal(raw: &str) -> Result<u32, FrameError> {
    if raw.is_empty()
        || (raw.len() > 1 && raw.starts_with('0'))
        || !raw.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(FrameError::InvalidKey);
    }
    raw.parse().map_err(|_| FrameError::InvalidKey)
}

#[cfg(all(test, not(feature = "godot_host")))]
mod layers_tests;
#[cfg(all(test, not(feature = "godot_host")))]
mod tests;
