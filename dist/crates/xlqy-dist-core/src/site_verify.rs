//! `verify --site <dir>`: everything a launcher would check, run locally over
//! an assembled site: layout gates, the key/channel/manifest signature chain,
//! every blob (stored + decoded digests) and every file entry's digest.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use anyhow::{ensure, Context, Result};
use rayon::prelude::*;
use sha2::{Digest, Sha256};

use crate::blob::decode_blob;
use crate::channel_codec::{decode_channel, decode_keyset};
use crate::envelope::{open, TrustedKeys, CHANNEL_TYPE, KEYSET_TYPE, MANIFEST_TYPE};
use crate::manifest_codec::decode_manifest;
use crate::model::{BlobRef, EntryKind, Manifest, Platform};
use crate::site::{check_site_layout, SiteStats};
use crate::store::{blob_rel_path, manifest_rel_path};
use crate::{hex_hash, parse_hash, sha256, Hash};

#[derive(Debug, Default)]
pub struct VerifyReport {
    pub stats: SiteStats,
    pub keyset_version: u64,
    pub channels: usize,
    /// Backups from authenticated channel pointers, by channel name.
    pub channel_backups: BTreeMap<String, (Hash, Vec<String>)>,
    /// Exactly the immutable files reachable from those pointers.
    pub channel_files: BTreeSet<String>,
    pub manifests: usize,
    pub blobs: usize,
    pub file_entries: usize,
    pub decoded_bytes: u64,
}

type SegKey = (Hash, u64, u64);
/// Per blob: decoded length and the copied bytes of wanted segments.
type BlobPass = (u64, Vec<(SegKey, Vec<u8>)>);

pub fn verify_site(site: &Path, roots: &TrustedKeys) -> Result<VerifyReport> {
    let report = VerifyReport {
        stats: check_site_layout(site)?,
        ..Default::default()
    };
    verify_tree(site, roots, None, report)
}

/// The same checks as [`verify_site`] over the `v1/` tree of an offline
/// payload ([`crate::offline`]): no Pages layout gates (no `_headers`, a
/// marker file at the top), but the full signature chain, no orphan or
/// missing blob, and every blob and file digest. A payload carries one
/// platform: channel entries of other platforms may name absent manifests,
/// entries of `platform` may not.
pub fn verify_payload(dir: &Path, roots: &TrustedKeys, platform: Platform) -> Result<VerifyReport> {
    verify_tree(dir, roots, Some(platform), VerifyReport::default())
}

fn verify_tree(
    site: &Path,
    roots: &TrustedKeys,
    only: Option<Platform>,
    mut report: VerifyReport,
) -> Result<VerifyReport> {
    let keyset_bytes = fs::read(site.join("v1/keys.xsg")).context("site has no v1/keys.xsg")?;
    let keyset = decode_keyset(&open(&keyset_bytes, KEYSET_TYPE, roots).context("keys.xsg")?)?;
    report.keyset_version = keyset.version;
    let release = keyset.trusted()?;
    // Manifests: name must equal digest; signature by release keys.
    let mut manifests: BTreeMap<Hash, (u64, Manifest)> = BTreeMap::new();
    for path in list_files(&site.join("v1/manifests"))? {
        let bytes = fs::read(&path)?;
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let sha = sha256(&bytes);
        ensure!(
            parse_hash(stem)? == sha,
            "manifest {stem} does not match its digest"
        );
        let payload =
            open(&bytes, MANIFEST_TYPE, &release).with_context(|| format!("manifest {stem}"))?;
        manifests.insert(sha, (bytes.len() as u64, decode_manifest(&payload)?));
    }
    report.manifests = manifests.len();
    for path in list_files(&site.join("v1/channels"))? {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let signed = fs::read(&path)?;
        let payload =
            open(&signed, CHANNEL_TYPE, &release).with_context(|| format!("channel {stem}"))?;
        let pointer = decode_channel(&payload)?;
        ensure!(
            pointer.channel == stem,
            "channel file {stem} holds channel {:?}",
            pointer.channel
        );
        ensure!(pointer.seq >= 1, "channel {stem} has seq 0");
        report
            .channel_backups
            .insert(stem.clone(), (sha256(&signed), pointer.backup_base_urls));
        for e in &pointer.entries {
            if only.is_some_and(|p| p != e.platform) {
                continue;
            }
            let (length, m) = manifests
                .get(&e.manifest_sha256)
                .with_context(|| format!("channel {stem} references a missing manifest"))?;
            ensure!(
                *length == e.manifest_length,
                "channel {stem}: manifest length mismatch"
            );
            ensure!(
                (m.product, m.platform, m.build_seq, m.version.as_str())
                    == (e.product, e.platform, e.build_seq, e.version.as_str()),
                "channel {stem}: entry does not match its manifest"
            );
            report
                .channel_files
                .insert(manifest_rel_path(&e.manifest_sha256));
            report
                .channel_files
                .extend(m.blobs.iter().map(|b| blob_rel_path(&b.sha256)));
        }
        report.channels += 1;
    }
    // Blobs: consistent across manifests, all present, no orphans.
    let mut blobs: BTreeMap<Hash, BlobRef> = BTreeMap::new();
    for (_, m) in manifests.values() {
        for b in &m.blobs {
            if let Some(previous) = blobs.insert(b.sha256, b.clone()) {
                ensure!(
                    previous == *b,
                    "blob {} described inconsistently",
                    hex_hash(&b.sha256)
                );
            }
        }
    }
    let on_disk: BTreeSet<String> = list_files(&site.join("v1/blobs"))?
        .into_iter()
        .map(|p| {
            p.strip_prefix(site)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    let expected: BTreeSet<String> = blobs.keys().map(blob_rel_path).collect();
    if let Some(orphan) = on_disk.difference(&expected).next() {
        anyhow::bail!("unreferenced blob in site: {orphan}");
    }
    report.blobs = blobs.len();
    // Entries: single-segment files are checked inside the blob pass;
    // multi-segment files collect their segment bytes and are checked after.
    let mut singles: HashMap<Hash, BTreeSet<(u64, u64, Hash)>> = HashMap::new();
    let mut multi: BTreeMap<Hash, (u64, Vec<SegKey>)> = BTreeMap::new();
    for (_, m) in manifests.values() {
        for e in m.entries.iter().filter(|e| e.kind == EntryKind::File) {
            report.file_entries += 1;
            let sha = e.sha256.expect("validated");
            let segs: Vec<SegKey> = e
                .segments
                .iter()
                .map(|s| (m.blobs[s.blob_index as usize].sha256, s.offset, s.length))
                .collect();
            match segs.as_slice() {
                [] => ensure!(
                    sha == sha256(b""),
                    "{:?}: empty file digest mismatch",
                    e.path
                ),
                [(blob, offset, length)] => {
                    singles
                        .entry(*blob)
                        .or_default()
                        .insert((*offset, *length, sha));
                }
                _ => {
                    multi.insert(sha, (e.size, segs));
                }
            }
        }
    }
    let wanted: BTreeSet<SegKey> = multi
        .values()
        .flat_map(|(_, s)| s.iter().copied())
        .collect();
    let results: Vec<BlobPass> = blobs
        .par_iter()
        .map(|(sha, blob)| {
            let stored = fs::read(site.join(blob_rel_path(sha)))?;
            let decoded = decode_blob(&stored, blob)?;
            if let Some(list) = singles.get(sha) {
                for (offset, length, expected) in list {
                    let slice = &decoded[*offset as usize..(*offset + *length) as usize];
                    ensure!(
                        sha256(slice) == *expected,
                        "file in blob {} has wrong digest",
                        hex_hash(sha)
                    );
                }
            }
            let segments = wanted
                .range((*sha, 0, 0)..=(*sha, u64::MAX, u64::MAX))
                .map(|k| (*k, decoded[k.1 as usize..(k.1 + k.2) as usize].to_vec()))
                .collect();
            Ok((blob.decoded_length, segments))
        })
        .collect::<Result<_>>()?;
    let mut segment_bytes: HashMap<SegKey, Vec<u8>> = HashMap::new();
    for (decoded_length, segments) in results {
        report.decoded_bytes += decoded_length;
        segment_bytes.extend(segments);
    }
    for (sha, (size, segs)) in &multi {
        let mut hasher = Sha256::new();
        let mut total = 0u64;
        for key in segs {
            let bytes = &segment_bytes[key];
            hasher.update(bytes);
            total += bytes.len() as u64;
        }
        ensure!(
            total == *size,
            "chunked file {} has wrong size",
            hex_hash(sha)
        );
        let digest: Hash = hasher.finalize().into();
        ensure!(
            digest == *sha,
            "chunked file {} has wrong digest",
            hex_hash(sha)
        );
    }
    Ok(report)
}

fn list_files(dir: &Path) -> Result<Vec<std::path::PathBuf>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in walkdir::WalkDir::new(dir).sort_by_file_name() {
        let entry = entry?;
        if entry.file_type().is_file() {
            files.push(entry.into_path());
        }
    }
    Ok(files)
}
