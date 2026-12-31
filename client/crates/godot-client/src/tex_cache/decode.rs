//! Pictures from their files, on the worker threads.

use crate::{
    apk_pack::NativeAssetStore,
    interface_art,
    map_view::GroundTiles,
    package_assets::{registry_path, AssetReference, PackageRequest},
};

pub(super) struct DecodedRgba {
    pub(super) key: String,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) pixels: Vec<u8>,
    /// See [`VisibleBox`]; only composed monster, pet and NPC frames need it.
    pub(super) visible: Option<VisibleBox>,
    /// Tiles of a ground block whose file could not be read.
    pub(super) missing: Vec<String>,
    /// The halves of the picture follow it in `pixels` (`interface_art`).
    pub(super) mipmaps: bool,
}

/// The visible pixels of a frame as `[left, top, right, bottom]` in texture
/// pixels (source `TmImgFrame` `OffsetX/OffsetY/Width/Height`).
pub type VisibleBox = [u32; 4];

/// The box of the pixels with any alpha, or `None` for an empty frame.
pub(crate) fn visible_box(pixels: &[u8], width: u32) -> Option<VisibleBox> {
    let mut found: Option<VisibleBox> = None;
    let row_bytes = width as usize * 4;
    if row_bytes == 0 {
        return None;
    }
    for (y, row) in pixels.chunks_exact(row_bytes).enumerate() {
        let opaque = |pixel: &[u8]| pixel[3] != 0;
        let Some(first) = row.chunks_exact(4).position(opaque) else {
            continue;
        };
        let last = row.chunks_exact(4).rposition(opaque).unwrap_or(first);
        let (left, right, y) = (first as u32, last as u32 + 1, y as u32);
        found = Some(found.map_or([left, y, right, y + 1], |b| {
            [b[0].min(left), b[1], b[2].max(right), y + 1]
        }));
    }
    found
}

/// The tiles of one ground block in one picture. A tile that cannot be read
/// leaves a dark field.
fn decode_ground(store: &NativeAssetStore, key: &str, tiles: &GroundTiles) -> DecodedRgba {
    const TILE: (u32, u32) = (128, 64);
    let (width, height) = (tiles.cols * TILE.0, tiles.rows() * TILE.1);
    let mut ground = image::RgbaImage::new(width, height);
    let mut missing = Vec::new();
    for (col, row, file) in tiles.files() {
        let tile = fallback_relative(&file)
            .and_then(|rel| decode_relative_image(store, &file, &rel).ok())
            .and_then(|tile| image::RgbaImage::from_raw(tile.width, tile.height, tile.pixels));
        let tile = tile.unwrap_or_else(|| {
            missing.push(file);
            image::RgbaImage::from_pixel(TILE.0, TILE.1, image::Rgba([26, 31, 24, 255]))
        });
        let tile = if tile.dimensions() == TILE {
            tile
        } else {
            image::imageops::resize(&tile, TILE.0, TILE.1, image::imageops::FilterType::Triangle)
        };
        let (x, y) = (i64::from(col * TILE.0), i64::from(row * TILE.1));
        image::imageops::replace(&mut ground, &tile, x, y);
    }
    DecodedRgba {
        key: key.to_owned(),
        width,
        height,
        visible: None,
        missing,
        mipmaps: false,
        pixels: ground.into_raw(),
    }
}

pub(super) fn decode_one(store: &NativeAssetStore, key: &str) -> Result<DecodedRgba, String> {
    if let Some(tiles) = GroundTiles::parse(key) {
        return Ok(decode_ground(store, key, &tiles));
    }
    if key.starts_with("xlqy://") {
        let req = PackageRequest::parse(key).map_err(|_| key.to_owned())?;
        return match req {
            PackageRequest::Sprite(k) => {
                let img = k.render_rgba(store).map_err(|_| key.to_owned())?;
                Ok(DecodedRgba {
                    key: key.to_owned(),
                    width: img.width(),
                    height: img.height(),
                    visible: visible_box(img.as_raw(), img.width()),
                    missing: Vec::new(),
                    mipmaps: false,
                    pixels: img.into_raw(),
                })
            }
            PackageRequest::Player(k) => {
                let img = k.render_rgba(store).map_err(|_| key.to_owned())?;
                Ok(DecodedRgba {
                    key: key.to_owned(),
                    width: img.width(),
                    height: img.height(),
                    visible: None,
                    missing: Vec::new(),
                    mipmaps: false,
                    pixels: img.into_raw(),
                })
            }
            PackageRequest::Mount(k) => {
                let img = k.render_rgba(store).map_err(|_| key.to_owned())?;
                Ok(DecodedRgba {
                    key: key.to_owned(),
                    width: img.width(),
                    height: img.height(),
                    visible: None,
                    missing: Vec::new(),
                    mipmaps: false,
                    pixels: img.into_raw(),
                })
            }
            PackageRequest::File(reference) => {
                let rel =
                    crate::package_assets::relative_path(reference).map_err(|_| key.to_owned())?;
                decode_relative_image(store, key, &rel)
            }
        };
    }

    let rel = fallback_relative(key).ok_or_else(|| key.to_owned())?;
    decode_relative_image(store, key, &rel)
}

/// Package-relative path of a plain (non-`xlqy://`) texture key.
///
/// Map objects store the source references `/png/source/image/...` and
/// `/png/source/tile/...`; the exported files live under `img/` and `tiles/`.
/// Those two go through the shared `package_assets::relative_path`; any other
/// `/png/source/...` reference (effect frames such as `png/source/magic/...`)
/// is exported under its own path. This is the Bevy client's
/// `resource_urls::static_image_url`.
pub(super) fn fallback_relative(key: &str) -> Option<String> {
    if let Some(rest) = key.strip_prefix("/static/") {
        return Some(rest.to_owned());
    }
    if let Some(rest) = key.strip_prefix("assets/") {
        return Some(rest.to_owned());
    }
    if let Some(mapped) = registry_path(key) {
        return Some(mapped.to_owned());
    }
    let source = key.trim_start_matches('/');
    if source.starts_with("png/source/image/") || source.starts_with("png/source/tile/") {
        return crate::package_assets::relative_path(AssetReference::Static(key)).ok();
    }
    Some(source.to_owned())
}

fn decode_relative_image(
    store: &NativeAssetStore,
    cache_key: &str,
    rel: &str,
) -> Result<DecodedRgba, String> {
    let read = |path: &str| {
        let bytes = store.read_relative(path).ok()?;
        image::load_from_memory(&bytes).ok()
    };
    let picture = interface_art::enlarged(rel)
        .and_then(|copy| read(&copy))
        .or_else(|| read(rel))
        .ok_or_else(|| cache_key.to_owned())?
        .to_rgba8();
    let (width, height) = picture.dimensions();
    let mipmaps = interface_art::needs_smaller_sizes(rel);
    Ok(DecodedRgba {
        key: cache_key.to_owned(),
        width,
        height,
        visible: None,
        missing: Vec::new(),
        mipmaps,
        pixels: if mipmaps {
            interface_art::with_smaller_sizes(picture)
        } else {
            picture.into_raw()
        },
    })
}
