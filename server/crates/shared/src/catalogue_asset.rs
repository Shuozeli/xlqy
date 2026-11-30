//! The static login catalogue as a build-time asset (snapshot.fbs
//! `CatalogueAsset`, `assets/catalogue/<locale>.fbs`).
//!
//! The `S2cCatalogue` frame (item, skill, entity-visual, task-query and
//! recipe definitions plus the locale's name table) never changes between
//! releases, yet it was ~1.9 MB of every login. The build exports it as an
//! asset; a client that loaded it sends its hash in the login
//! (`C2sLogin.catalogue_hash`, also `C2sRegister`/`C2sResume`/`C2sSetLocale`)
//! and the server sends the in-band frame only when the hashes differ. A
//! client without the field (0) gets the in-band frame exactly as before.
//!
//! The hash is FNV-1a 64 over the exact size-prefixed frame the client of
//! that locale would receive. It versions the content; it is not a security
//! boundary (the frame is still verified and decoded as FlatBuffers).

use anyhow::{anyhow, ensure, Result};
use flatbuffers::FlatBufferBuilder;

use crate::i18n::Locale;
use crate::proto::wrapper::xlqy3::proto as p;

/// `CatalogueAsset.format_version` this build writes and accepts.
pub const FORMAT_VERSION: u32 = 1;

/// Every locale a catalogue asset is exported for.
pub const LOCALES: [Locale; 2] = [Locale::ZhCn, Locale::En];

/// FNV-1a 64 of `bytes`. Never 0 for a real frame in practice; 0 on the
/// wire means "no asset".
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

/// The `CatalogueAsset` file bytes for `frame` (the localized, size-prefixed
/// `S2cCatalogue` frame of `locale`).
pub fn encode_asset(locale: Locale, frame: &[u8]) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(frame.len() + 64);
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
    b.finished_data().to_vec()
}

/// The verified frame and hash of a `CatalogueAsset` file for `locale`.
/// Fails closed on a wrong version, locale or hash, or a frame that is not
/// an `S2cCatalogue`.
pub fn decode_asset(bytes: &[u8], locale: Locale) -> Result<(u64, &[u8])> {
    let options = flatbuffers::VerifierOptions {
        max_tables: 16,
        ..Default::default()
    };
    let asset = flatbuffers::root_with_opts::<p::CatalogueAsset>(&options, bytes)
        .map_err(|error| anyhow!("catalogue asset: {error}"))?;
    ensure!(
        asset.format_version() == FORMAT_VERSION,
        "catalogue asset format {} is not {FORMAT_VERSION}",
        asset.format_version()
    );
    ensure!(
        asset.locale().0 == locale.wire_value(),
        "catalogue asset is for locale {}",
        asset.locale().0
    );
    let frame = asset
        .frame()
        .map(|frame| frame.bytes())
        .ok_or_else(|| anyhow!("catalogue asset has no frame"))?;
    ensure!(
        content_hash(frame) == asset.content_hash() && asset.content_hash() != 0,
        "catalogue asset hash mismatch"
    );
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame)
        .map_err(|error| anyhow!("catalogue asset frame: {error}"))?;
    ensure!(
        wrapper.msg_type() == p::AnyS2c::S2cCatalogue,
        "catalogue asset frame is not an S2cCatalogue"
    );
    Ok((asset.content_hash(), frame))
}

/// The `catalogue_hash` a raw C2s login/register/resume/set-locale frame
/// carries; 0 for every other frame and for older clients.
pub fn requested_hash(frame: &[u8]) -> u64 {
    let Ok(wrapper) = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame) else {
        return 0;
    };
    match wrapper.msg_type() {
        p::AnyC2s::C2sLogin => wrapper.msg_as_c2s_login().map(|m| m.catalogue_hash()),
        p::AnyC2s::C2sRegister => wrapper.msg_as_c2s_register().map(|m| m.catalogue_hash()),
        p::AnyC2s::C2sResume => wrapper.msg_as_c2s_resume().map(|m| m.catalogue_hash()),
        p::AnyC2s::C2sSetLocale => wrapper.msg_as_c2s_set_locale().map(|m| m.catalogue_hash()),
        _ => None,
    }
    .unwrap_or(0)
}

#[cfg(test)]
mod tests;
