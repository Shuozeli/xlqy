//! The static login catalogue as a build-time asset (snapshot.fbs
//! `CatalogueAsset`, `assets/catalogue/<locale>.fbs`; server side
//! `xlqy3_shared::catalogue_asset`).
//!
//! The client verifies the asset (format, locale, FNV-1a 64 of the embedded
//! `S2cCatalogue` frame, frame type) before installing it, then names its hash
//! in the login; the server then skips the ~1.9 MB in-band catalogue. A bad
//! asset fails closed: the caller refuses to log in instead of guessing.

use xlqy_core::i18n::Locale;

use crate::proto::wrapper::xlqy3::proto as p;

/// `CatalogueAsset.format_version` this client accepts.
pub const FORMAT_VERSION: u32 = 1;

/// FNV-1a 64 (the server's `catalogue_asset::content_hash`).
pub fn content_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// The asset path of `locale`'s catalogue, relative to `assets/`.
pub fn asset_path(locale: Locale) -> &'static str {
    match locale {
        Locale::ZhCn => "catalogue/zh-cn.fbs",
        Locale::En => "catalogue/en.fbs",
    }
}

/// Why an asset was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetRejection {
    Malformed,
    Version(u32),
    Locale(u8),
    HashMismatch,
    NotACatalogue,
}

/// The verified (hash, size-prefixed `S2cCatalogue` frame) of an asset file.
pub fn decode_asset(bytes: &[u8], locale: Locale) -> Result<(u64, &[u8]), AssetRejection> {
    let options = flatbuffers::VerifierOptions {
        max_tables: 16,
        ..Default::default()
    };
    let asset = flatbuffers::root_with_opts::<p::CatalogueAsset>(&options, bytes)
        .map_err(|_| AssetRejection::Malformed)?;
    if asset.format_version() != FORMAT_VERSION {
        return Err(AssetRejection::Version(asset.format_version()));
    }
    if asset.locale().0 != locale.wire_value() {
        return Err(AssetRejection::Locale(asset.locale().0));
    }
    let frame = asset
        .frame()
        .map(|frame| frame.bytes())
        .ok_or(AssetRejection::Malformed)?;
    if asset.content_hash() == 0 || content_hash(frame) != asset.content_hash() {
        return Err(AssetRejection::HashMismatch);
    }
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame)
        .map_err(|_| AssetRejection::NotACatalogue)?;
    if wrapper.msg_type() != p::AnyS2c::S2cCatalogue {
        return Err(AssetRejection::NotACatalogue);
    }
    Ok((asset.content_hash(), frame))
}

/// Whether `frame` (one size-prefixed game frame) is an `S2cCatalogue`. A
/// bounds-checked peek at the wrapper's union type, so the socket path can
/// spot the in-band catalogue without verifying every frame twice.
pub fn is_catalogue_frame(frame: &[u8]) -> bool {
    let read_u16 = |at: usize| {
        frame
            .get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let read_u32 = |at: usize| {
        frame
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let union_type = || -> Option<u8> {
        let table = 4 + read_u32(4)? as usize;
        let back = read_u32(table)? as i32;
        let vtable = usize::try_from(table as i64 - i64::from(back)).ok()?;
        if read_u16(vtable)? <= 4 {
            return None;
        }
        let field = read_u16(vtable + 4)? as usize;
        if field == 0 {
            return None;
        }
        frame.get(table + field).copied()
    };
    union_type() == Some(p::AnyS2c::S2cCatalogue.0)
}

/// A remembered in-band catalogue: the hash of the installed asset it was
/// received against (8 bytes, little endian), then the frame wrapped in the
/// same `CatalogueAsset` table the build exports.
///
/// When the server's catalogue differs from the installed asset (a
/// server-only release), the server sends the ~1.9 MB frame in-band on every
/// login. Keeping it lets the next login name its hash instead, so the
/// frame crosses the network once per server catalogue, not once per login.
pub fn encode_in_band_record(locale: Locale, asset_hash: u64, frame: &[u8]) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(frame.len() + 64);
    let bytes = b.create_vector(frame);
    let root = p::CatalogueAsset::create(
        &mut b,
        &p::CatalogueAssetArgs {
            format_version: FORMAT_VERSION,
            locale: p::Locale(locale.wire_value()),
            content_hash: content_hash(frame),
            frame: Some(bytes),
        },
    );
    b.finish_minimal(root);
    let mut record = asset_hash.to_le_bytes().to_vec();
    record.extend_from_slice(b.finished_data());
    record
}

/// The verified (hash, frame) of a remembered in-band catalogue, or `None`
/// when it was received against another asset (the game was updated), is
/// for another locale, or fails any `decode_asset` check.
pub fn decode_in_band_record(
    record: &[u8],
    locale: Locale,
    asset_hash: u64,
) -> Option<(u64, &[u8])> {
    let stored: [u8; 8] = record.get(..8)?.try_into().ok()?;
    if u64::from_le_bytes(stored) != asset_hash {
        return None;
    }
    decode_asset(&record[8..], locale).ok()
}

#[cfg(test)]
#[path = "catalogue_asset_tests.rs"]
mod tests;
