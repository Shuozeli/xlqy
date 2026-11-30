//! Store-level release operations behind `sign`, `keyset` and `channel`.

use std::fs;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use ed25519_dalek::{SigningKey, VerifyingKey};

use crate::channel_codec::{
    decode_channel, decode_keyset, encode_channel, encode_keyset, validate_channel_name,
};
use crate::envelope::{parse_unverified, seal, CHANNEL_TYPE, KEYSET_TYPE, MANIFEST_TYPE};
use crate::keys::key_id;
use crate::manifest_codec::decode_manifest;
use crate::model::*;
use crate::store::{write_atomic, Store};
use crate::Hash;

/// Sign a pending (unsigned) manifest and store it. Returns its digest.
pub fn sign_manifest(store: &Store, pending: &Path, key: &SigningKey) -> Result<(Hash, u64)> {
    let payload = fs::read(pending).with_context(|| format!("read {}", pending.display()))?;
    decode_manifest(&payload).context("pending manifest is invalid")?;
    if let Ok(bytes) = fs::read(store.keyset_path()) {
        let keyset = decode_keyset(&parse_unverified(&bytes)?.payload)?;
        let id = key_id(&key.verifying_key());
        ensure!(
            keyset.release_keys.iter().any(|k| k.key_id == id),
            "signing key {} is not a release key in the store's keys.xsg",
            hex::encode(id)
        );
    }
    let signed = seal(MANIFEST_TYPE, &payload, &[key])?;
    let length = signed.len() as u64;
    Ok((store.put_manifest(&signed)?, length))
}

/// Root-sign a new key set. Its version must exceed the stored one.
pub fn write_keyset(
    store: &Store,
    roots: &[&SigningKey],
    release: &[VerifyingKey],
    version: u64,
    threshold: u8,
) -> Result<()> {
    ensure!(!release.is_empty(), "at least one release key is required");
    if let Ok(bytes) = fs::read(store.keyset_path()) {
        let current = decode_keyset(&parse_unverified(&bytes)?.payload)?;
        ensure!(
            version > current.version,
            "keyset version must exceed {}",
            current.version
        );
    }
    let keyset = KeySet {
        version,
        release_keys: release
            .iter()
            .map(|k| KeyRef {
                key_id: key_id(k),
                public: k.to_bytes(),
                not_after_unix: 0,
            })
            .collect(),
        threshold,
    };
    let payload = encode_keyset(&keyset);
    decode_keyset(&payload)?;
    write_atomic(&store.keyset_path(), &seal(KEYSET_TYPE, &payload, roots)?)
}

/// One `--set product/platform=build_seq` request.
#[derive(Clone, Debug)]
pub struct ChannelSet {
    pub product: Product,
    pub platform: Platform,
    pub build_seq: u64,
}

impl ChannelSet {
    pub fn parse(text: &str) -> Result<Self> {
        let (target, seq) = text
            .split_once('=')
            .context("--set must be product/platform=build_seq")?;
        let (product, platform) = target
            .split_once('/')
            .context("--set needs product/platform")?;
        Ok(Self {
            product: Product::parse(product)?,
            platform: Platform::parse(platform)?,
            build_seq: seq.parse().context("build_seq must be an integer")?,
        })
    }
}

pub struct ChannelUpdate<'a> {
    pub name: &'a str,
    pub sets: &'a [ChannelSet],
    pub base_urls: &'a [String],
    /// Backup mirrors (`ChannelPointer.backup_base_urls`); empty keeps the
    /// previous pointer's list, like `base_urls`.
    pub backup_base_urls: &'a [String],
    /// Drop the previous pointer's backup list instead of keeping it.
    pub clear_backup_base_urls: bool,
    pub issued_unix: u64,
    pub expires_unix: u64,
    pub allow_downgrade: bool,
}

/// Produce and store the next channel pointer (`seq` + 1). Never publishes.
pub fn update_channel(
    store: &Store,
    key: &SigningKey,
    update: &ChannelUpdate,
) -> Result<ChannelPointer> {
    validate_channel_name(update.name)?;
    let previous = match fs::read(store.channel_path(update.name)) {
        Ok(bytes) => Some(decode_channel(&parse_unverified(&bytes)?.payload)?),
        Err(_) => None,
    };
    let mut entries: Vec<ChannelEntry> = previous
        .as_ref()
        .map(|p| p.entries.clone())
        .unwrap_or_default();
    let manifests = store.signed_manifests()?;
    for set in update.sets {
        let mut found = None;
        for (sha, bytes) in &manifests {
            let parsed = parse_unverified(bytes)?;
            ensure!(
                parsed.payload_type == MANIFEST_TYPE,
                "store manifest has wrong type"
            );
            let m = decode_manifest(&parsed.payload)?;
            if (m.product, m.platform, m.build_seq) == (set.product, set.platform, set.build_seq) {
                ensure!(found.is_none(), "two signed manifests for {set:?}");
                found = Some((*sha, bytes.len() as u64, m.version));
            }
        }
        let Some((sha, length, version)) = found else {
            bail!("no signed manifest for {set:?} (run build + sign first)");
        };
        let slot = entries
            .iter_mut()
            .find(|e| (e.product, e.platform) == (set.product, set.platform));
        if let Some(existing) = &slot {
            if set.build_seq < existing.build_seq && !update.allow_downgrade {
                bail!(
                    "{set:?} would downgrade from {}; pass --allow-downgrade",
                    existing.build_seq
                );
            }
        }
        let entry = ChannelEntry {
            product: set.product,
            platform: set.platform,
            build_seq: set.build_seq,
            version,
            manifest_sha256: sha,
            manifest_length: length,
            mandatory_min_build_seq: 0,
            rollout_permille: 1000,
            allow_downgrade: update.allow_downgrade,
        };
        match slot {
            Some(existing) => *existing = entry,
            None => entries.push(entry),
        }
    }
    entries.sort_by_key(|e| (e.product, e.platform));
    let base_urls = if update.base_urls.is_empty() {
        previous
            .as_ref()
            .map(|p| p.base_urls.clone())
            .unwrap_or_default()
    } else {
        update.base_urls.to_vec()
    };
    let backup_base_urls = if update.clear_backup_base_urls {
        Vec::new()
    } else if update.backup_base_urls.is_empty() {
        previous
            .as_ref()
            .map(|p| p.backup_base_urls.clone())
            .unwrap_or_default()
    } else {
        update.backup_base_urls.to_vec()
    };
    for url in &backup_base_urls {
        ensure!(
            url.starts_with("https://") || url.starts_with("http://"),
            "backup mirror URL must be http(s): {url:?}"
        );
    }
    ensure!(
        !backup_base_urls.iter().any(|u| base_urls.contains(u)),
        "a mirror cannot be both a base URL and a backup base URL"
    );
    let pointer = ChannelPointer {
        channel: update.name.to_string(),
        seq: previous.as_ref().map_or(1, |p| p.seq + 1),
        issued_unix: update.issued_unix,
        expires_unix: update.expires_unix,
        base_urls,
        entries,
        backup_base_urls,
    };
    let signed = seal(CHANNEL_TYPE, &encode_channel(&pointer), &[key])?;
    write_atomic(
        &store.channel_history_path(update.name, pointer.seq),
        &signed,
    )?;
    write_atomic(&store.channel_path(update.name), &signed)?;
    Ok(pointer)
}
