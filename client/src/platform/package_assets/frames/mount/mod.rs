//! Package-local equivalent of the source `/mount/{profession}-{id}-{gender}` renderer.
//! The source v2 declaration is compiled into typed constants at build time.

mod crop;
mod key;
mod render;

#[cfg(all(test, not(feature = "godot_host")))]
mod build_declaration;

use std::fmt;

use super::super::AssetError;

pub use key::MountFrameKey;

const MOUNTED_Z_OFFSET: i64 = 60;

#[derive(Clone, Copy)]
struct Layer {
    sheet: &'static str,
    frame_width: u32,
    frame_height: u32,
    center_x: i64,
    center_y: i64,
}

#[derive(Clone, Copy)]
struct EquipmentLayer {
    id: u32,
    layer: Layer,
}

/// Source 武器特效 for 骑站/骑行 in the player "packed cells" layout: each
/// frame is `[width, height, left, top]` on the glow's own canvas.
#[derive(Clone, Copy)]
struct GlowLayer {
    class: u32,
    sheet: &'static str,
    cell_width: u32,
    cell_height: u32,
    center_x: i64,
    center_y: i64,
    frames: &'static [[i64; 4]],
}

struct RiderAction {
    clothes: Layer,
    weapon: Layer,
    equipment_clothes: &'static [EquipmentLayer],
    equipment_weapons: &'static [EquipmentLayer],
    weapon_effects: &'static [GlowLayer],
    orders: &'static [&'static str],
}

struct MountVisual {
    key: &'static str,
    stand: Layer,
    run: Layer,
}

struct RiderVisual {
    key: &'static str,
    stand: RiderAction,
    run: RiderAction,
}

include!(concat!(env!("OUT_DIR"), "/native_mount_manifest.rs"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MountFrameError {
    InvalidKey,
    MissingDeclaration,
    InvalidGeometry,
    Asset(AssetError),
    Decode(String),
    OutOfRange,
    #[cfg_attr(not(test), allow(dead_code))]
    Encode(String),
}

impl fmt::Display for MountFrameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKey => formatter.write_str("invalid packaged mount frame key"),
            Self::MissingDeclaration => formatter.write_str("mount render declaration is missing"),
            Self::InvalidGeometry => formatter.write_str("mount composite geometry is invalid"),
            Self::Asset(error) => write!(formatter, "{error}"),
            Self::Decode(error) => write!(formatter, "mount layer decode failed: {error}"),
            Self::OutOfRange => formatter.write_str("mount frame outside sheet"),
            Self::Encode(error) => write!(formatter, "mount frame PNG encode failed: {error}"),
        }
    }
}

impl std::error::Error for MountFrameError {}

impl From<AssetError> for MountFrameError {
    fn from(error: AssetError) -> Self {
        Self::Asset(error)
    }
}

#[cfg(all(test, not(feature = "godot_host")))]
mod glow_tests;
#[cfg(all(test, not(feature = "godot_host")))]
mod tests;
