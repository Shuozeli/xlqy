//! Target-independent package asset identities and generated actor frames.
//!
//! Native builds read the immutable `assets/` package from disk; the browser
//! and Electron builds fetch the same relative files from the static asset
//! origin. Both run the one renderer in `frames`, so a generated sprite,
//! paper-doll or mount frame never comes from the game server. Registry and
//! map lookups are typed tables generated at build time; no runtime JSON is
//! read.

pub mod blocks;
#[cfg(all(any(target_arch = "wasm32", test), not(feature = "godot_host")))]
pub mod build_budget;
#[allow(dead_code)]
pub mod content_index;
/// Bounded egui byte cache used by the native `xlqy://` loader.
#[cfg(all(any(not(target_arch = "wasm32"), test), not(feature = "godot_host")))]
#[allow(dead_code)]
pub mod egui_cache;
/// Bounded decoded `ColorImage` cache for the non-blocking browser egui loader.
#[cfg(all(any(target_arch = "wasm32", test), not(feature = "godot_host")))]
pub mod egui_image_cache;
pub mod frames;
mod maps;
#[allow(dead_code)]
mod memory;
pub(crate) mod reference;
mod request;
pub mod sheet_cache;
pub mod wants;
#[allow(dead_code)]
pub mod stream;
#[cfg(any(target_arch = "wasm32", test))]
pub mod xsb;
#[cfg(any(target_arch = "wasm32", test))]
pub mod xsf;
#[cfg(any(target_arch = "wasm32", test))]
pub mod xsm;

pub use maps::map_file;
#[allow(unused_imports)]
pub use memory::MemoryPackage;
pub use reference::{ActorCategory, AssetReference};
pub use request::{PackageRequest, RequestError};

include!(concat!(env!("OUT_DIR"), "/package_asset_registry.rs"));
const _: () = assert!(PACKAGE_ASSET_ENTRIES.len() == PACKAGE_ASSET_ENTRY_COUNT);

/// Bound raw compressed bytes before handing an image to a decoder.
pub const MAX_ASSET_BYTES: usize = 64 * 1024 * 1024;

// Root, symlink and duplicate-ID failures only arise from the native
// disk-backed package; fetchers share the rest.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AssetError {
    InvalidRoot,
    InvalidReference,
    DuplicateId,
    UnknownId,
    MissingFile,
    Symlink,
    OutsidePackage,
    NotFile,
    TooLarge,
    ReadFailed,
}

impl std::fmt::Display for AssetError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "packaged asset error: {self:?}")
    }
}

impl std::error::Error for AssetError {}

/// The only file access the frame renderers perform.
pub trait PackageRead {
    fn read(&self, reference: AssetReference<'_>) -> Result<Vec<u8>, AssetError>;

    /// An already decoded RGBA sheet, when this package keeps one. `None`
    /// makes a renderer stream the compressed file from `read` instead.
    fn decoded_sheet(
        &self,
        _reference: AssetReference<'_>,
    ) -> Option<std::sync::Arc<frames::DecodedSheet>> {
        None
    }

    /// The sheet's pixel size when this package serves it as decoded cells
    /// (`xsf`) instead of a file; a sprite crop needs it to place its grid.
    fn sheet_size(&self, _reference: AssetReference<'_>) -> Option<(u32, u32)> {
        None
    }

    /// The `width` x `height` RGBA rectangle at (`x`, `y`) of a sheet, when
    /// this package has the decoded cell that holds it. Renderers ask this
    /// before `decoded_sheet` and `read`; `None` takes those paths.
    fn decoded_cell(
        &self,
        _reference: AssetReference<'_>,
        _x: u32,
        _y: u32,
        _width: u32,
        _height: u32,
    ) -> Option<image::RgbaImage> {
        None
    }
}

/// The versioned registry's relative file for an asset ID.
pub fn registry_path(id: &str) -> Option<&'static str> {
    PACKAGE_ASSET_ENTRIES
        .binary_search_by(|(entry, _)| (*entry).cmp(id))
        .ok()
        .map(|index| PACKAGE_ASSET_ENTRIES[index].1)
}

/// The checked `assets/`-relative path a reference names, for fetchers that
/// address the package by URL instead of by a local root.
pub fn relative_path(reference: AssetReference<'_>) -> Result<String, AssetError> {
    let path = match reference {
        AssetReference::RegistryId(id) => {
            reference::safe_registry_id(id)?;
            let path = registry_path(id).ok_or(AssetError::UnknownId)?;
            reference::safe_relative_path(path)?
        }
        AssetReference::Static(path) => reference::static_path(path)?,
        AssetReference::ActorSheet(category, id) => reference::sheet_path(category, id)?,
        AssetReference::EnlargedActorSheet(category, id) => {
            reference::enlarged_sheet_path(category, id)?
        }
        AssetReference::BlockSheet(category, id) => {
            reference::block_sheet_path(category, id)?
        }
    };
    path.to_str()
        .map(|path| path.replace('\\', "/"))
        .ok_or(AssetError::InvalidReference)
}

#[cfg(any(target_arch = "wasm32", test))]
/// `{base}/assets/{relative}` with every byte outside the URI unreserved set
/// percent-encoded per path segment (source paths contain CJK names).
pub fn file_url(base: &str, relative: &str) -> String {
    let mut url = format!("{}/assets", base.trim_end_matches('/'));
    for segment in relative.split('/') {
        url.push('/');
        for byte in segment.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                url.push(char::from(byte));
            } else {
                url.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    url
}

/// A source sprite descriptor's frame identity as a package URI. `None` means
/// the descriptor cannot name a package frame; callers must not substitute a
/// server route.
#[allow(clippy::too_many_arguments)]
pub fn generated_sprite_uri(
    frame_base: &str,
    action: Option<&str>,
    extra: &str,
    direction: u32,
    frame: u32,
    logical_width: u32,
    logical_height: u32,
    columns: u32,
    rows: u32,
) -> Option<String> {
    if frame_base.starts_with("player/") || frame_base.starts_with("/player/") {
        let look = frames::parse_equipment_appearance(extra)?;
        return frames::player::PlayerFrameKey::from_source_base(
            frame_base, action, direction, frame, look.cloth, look.weapon,
        )
        .ok()
        .map(|key| key.with_weapon_class(look.weapon_class.into()).uri());
    }
    if frame_base.starts_with("mount/") || frame_base.starts_with("/mount/") {
        let look = frames::parse_equipment_appearance(extra)?;
        return frames::mount::MountFrameKey::from_source_base(
            frame_base, action, direction, frame, look.cloth, look.weapon,
        )
        .ok()
        .map(|key| key.with_weapon_class(look.weapon_class.into()).uri());
    }
    frames::SpriteFrameKey::from_source_base(
        frame_base,
        direction,
        frame,
        logical_width,
        logical_height,
        columns,
        rows,
    )
    .ok()
    .map(|key| key.uri())
}

/// [`generated_sprite_uri`], with player and mount frames from the enlarged
/// sheets where all sheets of the frame have an enlarged copy.
#[allow(clippy::too_many_arguments)]
#[cfg_attr(feature = "godot_host", allow(dead_code))]
pub fn enlarged_layers_uri(
    frame_base: &str,
    action: Option<&str>,
    extra: &str,
    direction: u32,
    frame: u32,
    logical_width: u32,
    logical_height: u32,
    columns: u32,
    rows: u32,
) -> Option<String> {
    let uri = generated_sprite_uri(
        frame_base, action, extra, direction, frame, logical_width, logical_height, columns, rows,
    )?;
    if let Ok(key) = frames::player::PlayerFrameKey::parse(&uri) {
        return Some(key.enlarged().uri());
    }
    match frames::mount::MountFrameKey::parse(&uri) {
        Ok(key) => Some(key.enlarged().uri()),
        Err(_) => Some(uri),
    }
}

/// The same generated sprite frame from the enlarged copy of its sheet;
/// `split` when each direction of that copy is a file of its own.
pub fn enlarged_sprite_uri(uri: &str, split: bool) -> Option<String> {
    let key = frames::SpriteFrameKey::parse(uri).ok()?;
    Some(key.enlarged(split).uri())
}

/// The same generated sprite frame from the sheet's block pictures (`blocks`).
#[cfg_attr(feature = "godot_host", allow(dead_code))]
pub fn block_sprite_uri(uri: &str) -> Option<String> {
    let key = frames::SpriteFrameKey::parse(uri).ok()?;
    Some(key.in_blocks().uri())
}

#[cfg(all(test, not(feature = "godot_host")))]
mod tests;
