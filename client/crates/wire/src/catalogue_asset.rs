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

#[cfg(test)]
#[path = "catalogue_asset_tests.rs"]
mod tests;
