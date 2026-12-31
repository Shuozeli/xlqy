//! XLQY distribution core: the content model shared by the release tool
//! (`xlqy-dist`) and the future Tauri launcher.
//!
//! Design: `docs/installer-launcher-design.md` §3 (content model), §3.4
//! (`schema/dist/dist.fbs`), §3.5 (keys), §6 (release pipeline).
//!
//! Everything a CDN serves is a FlatBuffer in a signed envelope
//! ([`envelope`]) or an opaque zstd blob named by its SHA-256 ([`blob`]).

pub mod blob;
pub mod build;
pub mod channel_codec;
pub mod chunk;
pub mod envelope;
pub mod filepack;
pub mod keys;
pub mod manifest_codec;
pub mod model;
pub mod offline;
pub mod pack;
pub mod paths;
pub mod prior;
pub mod release;
pub mod release_packs;
pub mod scan;
pub mod site;
pub mod site_verify;
pub mod store;
pub mod trust;

/// Generated FlatBuffers code for `schema/dist/dist.fbs`.
#[allow(
    clippy::all,
    unused_imports,
    dead_code,
    non_snake_case,
    mismatched_lifetime_syntaxes
)]
pub mod schema {
    include!(concat!(env!("OUT_DIR"), "/dist_generated.rs"));
}

/// A SHA-256 digest.
pub type Hash = [u8; 32];

/// SHA-256 of `bytes`.
pub fn sha256(bytes: &[u8]) -> Hash {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).into()
}

/// Lower-case hex of a digest (URL / file name form).
pub fn hex_hash(hash: &Hash) -> String {
    hex::encode(hash)
}

/// Parse a 64-character lower-case hex digest.
pub fn parse_hash(text: &str) -> anyhow::Result<Hash> {
    let bytes = hex::decode(text)?;
    bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("digest must be 32 bytes: {text}"))
}

pub const MIB: u64 = 1024 * 1024;
