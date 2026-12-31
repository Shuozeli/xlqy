//! `state/installed.xst`: the launcher's single commit point (design §4.5).
//!
//! File = `XLQYIST1` magic || SHA-256(payload) || payload, where payload is
//! an `InstallState` FlatBuffer from `schema/dist/dist.fbs`. Unknown format
//! versions, bad checksums and malformed buffers fail closed. Writes are
//! durable and atomic ([`crate::fsutil::write_durable`]).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{ensure, Context, Result};
use flatbuffers::FlatBufferBuilder;
use xlqy_dist_core::model::{Platform, Product};
use xlqy_dist_core::schema::xlqy::dist as fb;
use xlqy_dist_core::trust::TrustState;
use xlqy_dist_core::{sha256, Hash};

use crate::error::{fail, Kind};

pub const MAGIC: &[u8; 8] = b"XLQYIST1";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub build_seq: u64,
    pub version: String,
    pub manifest_sha256: Hash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallState {
    pub product: Product,
    pub platform: Platform,
    pub channel: String,
    pub current: Option<Installed>,
    pub previous: Option<Installed>,
    pub trust: TrustState,
    pub updated_unix: u64,
}

impl InstallState {
    pub fn empty(product: Product, platform: Platform, channel: &str) -> Self {
        Self {
            product,
            platform,
            channel: channel.to_string(),
            current: None,
            previous: None,
            trust: TrustState::default(),
            updated_unix: 0,
        }
    }
}

fn encode_version<'a>(
    fbb: &mut FlatBufferBuilder<'a>,
    v: &Option<Installed>,
) -> Option<flatbuffers::WIPOffset<fb::InstalledVersion<'a>>> {
    v.as_ref().map(|v| {
        let version = fbb.create_string(&v.version);
        let sha = fbb.create_vector(&v.manifest_sha256);
        fb::InstalledVersion::create(
            fbb,
            &fb::InstalledVersionArgs {
                build_seq: v.build_seq,
                version: Some(version),
                manifest_sha256: Some(sha),
            },
        )
    })
}

pub fn encode(state: &InstallState) -> Vec<u8> {
    let mut fbb = FlatBufferBuilder::with_capacity(512);
    let current = encode_version(&mut fbb, &state.current);
    let previous = encode_version(&mut fbb, &state.previous);
    let channels: Vec<_> = state
        .trust
        .channels
        .iter()
        .map(|(name, (seq, digest))| {
            let channel = fbb.create_string(name);
            let digest = fbb.create_vector(digest);
            fb::TrustedChannel::create(
                &mut fbb,
                &fb::TrustedChannelArgs {
                    channel: Some(channel),
                    seq: *seq,
                    pointer_sha256: Some(digest),
                },
            )
        })
        .collect();
    let channels = fbb.create_vector(&channels);
    let keyset_sha = state.trust.keyset_digest.map(|d| fbb.create_vector(&d));
    let channel = fbb.create_string(&state.channel);
    let root = fb::InstallState::create(
        &mut fbb,
        &fb::InstallStateArgs {
            format_version: FORMAT_VERSION,
            product: fb::Product(state.product.to_wire()),
            platform: fb::Platform(state.platform.to_wire()),
            channel: Some(channel),
            current,
            previous,
            keyset_version: state.trust.keyset_version,
            keyset_sha256: keyset_sha,
            channels: Some(channels),
            updated_unix: state.updated_unix,
        },
    );
    fbb.finish(root, None);
    let payload = fbb.finished_data();
    let mut out = Vec::with_capacity(40 + payload.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&sha256(payload));
    out.extend_from_slice(payload);
    out
}

fn hash32(bytes: Option<flatbuffers::Vector<'_, u8>>, what: &str) -> Result<Hash> {
    bytes
        .with_context(|| format!("missing {what}"))?
        .bytes()
        .try_into()
        .map_err(|_| anyhow::anyhow!("{what} must be 32 bytes"))
}

pub fn decode(bytes: &[u8]) -> Result<InstallState> {
    ensure!(
        bytes.len() > 40 && &bytes[..8] == MAGIC,
        "not an XLQY install state"
    );
    let payload = &bytes[40..];
    ensure!(
        sha256(payload)[..] == bytes[8..40],
        "install state checksum mismatch"
    );
    let root = flatbuffers::root::<fb::InstallState>(payload).context("invalid InstallState")?;
    ensure!(
        root.format_version() == FORMAT_VERSION,
        "unsupported install state format {}",
        root.format_version()
    );
    let installed = |v: Option<fb::InstalledVersion<'_>>| -> Result<Option<Installed>> {
        v.map(|v| {
            Ok(Installed {
                build_seq: v.build_seq(),
                version: v.version().to_string(),
                manifest_sha256: hash32(Some(v.manifest_sha256()), "manifest_sha256")?,
            })
        })
        .transpose()
    };
    let mut channels = BTreeMap::new();
    for c in root.channels().into_iter().flatten() {
        channels.insert(
            c.channel().to_string(),
            (c.seq(), hash32(Some(c.pointer_sha256()), "pointer_sha256")?),
        );
    }
    Ok(InstallState {
        product: Product::from_wire(root.product().0)?,
        platform: Platform::from_wire(root.platform().0)?,
        channel: root.channel().unwrap_or("stable").to_string(),
        current: installed(root.current())?,
        previous: installed(root.previous())?,
        trust: TrustState {
            keyset_version: root.keyset_version(),
            keyset_digest: root
                .keyset_sha256()
                .map(|v| hash32(Some(v), "keyset_sha256"))
                .transpose()?,
            channels,
        },
        updated_unix: root.updated_unix(),
    })
}

/// `Ok(None)` when no state exists yet; corrupt state is an error.
pub fn load(path: &Path) -> Result<Option<InstallState>> {
    match fs::read(path) {
        Ok(bytes) => decode(&bytes)
            .map(Some)
            .map_err(|e| fail(Kind::Internal, format!("{}: {e:#}", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
    }
}

pub fn save(path: &Path, state: &InstallState) -> Result<()> {
    crate::fsutil::write_durable(path, &encode(state))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> InstallState {
        let mut state = InstallState::empty(Product::Game, Platform::MacosArm64, "beta");
        state.current = Some(Installed {
            build_seq: 2,
            version: "0.0.2".into(),
            manifest_sha256: [2; 32],
        });
        state.previous = Some(Installed {
            build_seq: 1,
            version: "0.0.1".into(),
            manifest_sha256: [1; 32],
        });
        state.trust.keyset_version = 3;
        state.trust.keyset_digest = Some([3; 32]);
        state.trust.channels.insert("beta".into(), (7, [7; 32]));
        state.updated_unix = 1_700_000_000;
        state
    }

    #[test]
    fn state_round_trips() {
        // Arrange
        let state = sample();

        // Act
        let back = decode(&encode(&state)).unwrap();

        // Assert
        assert_eq!(back, state);
    }

    #[test]
    fn any_flipped_byte_is_rejected() {
        // Arrange
        let bytes = encode(&sample());

        // Act
        let accepted = (0..bytes.len())
            .filter(|&i| {
                let mut tampered = bytes.clone();
                tampered[i] ^= 0x01;
                decode(&tampered).is_ok()
            })
            .count();

        // Assert
        assert_eq!(accepted, 0);
    }

    #[test]
    fn missing_state_loads_as_none() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();

        // Act
        let loaded = load(&dir.path().join("installed.xst")).unwrap();

        // Assert
        assert!(loaded.is_none());
    }
}
