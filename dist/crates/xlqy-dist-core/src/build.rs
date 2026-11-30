//! `xlqy-dist build`: scanned tree -> pieces -> reuse or pack -> manifest.

use std::collections::{BTreeSet, HashMap};
use std::fs;

use anyhow::{Context, Result};
use rayon::prelude::*;

use crate::chunk::chunk_ranges;
use crate::model::*;
use crate::pack::{build_blobs, plan_blobs, Piece};
use crate::prior::{PieceLoc, PriorIndex};
use crate::scan::{ScanItem, ScannedFile};
use crate::store::Store;
use crate::{sha256, Hash};

/// Everything in the manifest that does not come from the scanned tree.
#[derive(Clone, Debug)]
pub struct BuildSpec {
    pub product: Product,
    pub platform: Platform,
    pub version: String,
    pub build_seq: u64,
    pub source_commit: Option<String>,
    pub protocol_tag: Vec<u8>,
    pub save_schema_version: u32,
    pub min_launcher_build_seq: u64,
    pub launch: Option<LaunchSpec>,
    /// Fixed timestamp (e.g. `SOURCE_DATE_EPOCH`) so rebuilds are identical.
    pub created_unix: u64,
    pub params: PackParams,
}

#[derive(Clone, Debug, Default)]
pub struct BuildReport {
    pub entries: usize,
    pub files: usize,
    pub install_size: u64,
    pub pieces: usize,
    pub pieces_reused: usize,
    pub chunked_files: usize,
    pub blobs_total: usize,
    pub blobs_new: usize,
    pub blobs_reused: usize,
    pub blobs_newly_written: usize,
    pub new_stored_bytes: u64,
    pub new_decoded_bytes: u64,
    pub reused_stored_bytes: u64,
    pub total_stored_bytes: u64,
}

pub fn build(
    items: &[ScanItem],
    spec: &BuildSpec,
    prior: &PriorIndex,
    store: &Store,
) -> Result<(Manifest, BuildReport)> {
    let params = &spec.params;
    let files: Vec<&ScannedFile> = items
        .iter()
        .filter_map(|i| match i {
            ScanItem::File(f) => Some(f),
            _ => None,
        })
        .collect();
    // 1. Split files into pieces (large files by FastCDC).
    let per_file: Vec<Vec<Piece>> = files
        .par_iter()
        .map(|f| file_pieces(f, params))
        .collect::<Result<_>>()?;
    let mut report = BuildReport {
        entries: items.len(),
        files: files.len(),
        chunked_files: files
            .iter()
            .filter(|f| f.size > params.chunk_threshold)
            .count(),
        ..Default::default()
    };
    // 2. Reuse from previous manifests, dedupe the rest.
    let mut locations: HashMap<Hash, PieceLoc> = HashMap::new();
    let mut fresh: Vec<Piece> = Vec::new();
    let mut fresh_seen: BTreeSet<Hash> = BTreeSet::new();
    for piece in per_file.iter().flatten() {
        report.pieces += 1;
        if let Some(loc) = prior.pieces.get(&piece.sha256) {
            report.pieces_reused += 1;
            locations.insert(piece.sha256, *loc);
        } else if fresh_seen.insert(piece.sha256) {
            fresh.push(piece.clone());
        }
    }
    // 3. Pack new pieces into blobs.
    let plans = plan_blobs(fresh, params);
    let built = build_blobs(&plans, params, store)?;
    let mut blobs: HashMap<Hash, BlobRef> = HashMap::new();
    for b in &built {
        report.blobs_new += 1;
        report.blobs_newly_written += usize::from(b.newly_written);
        report.new_stored_bytes += b.blob.stored_length;
        report.new_decoded_bytes += b.blob.decoded_length;
        for &(sha, offset, length) in &b.pieces {
            locations.insert(
                sha,
                PieceLoc {
                    blob: b.blob.sha256,
                    offset,
                    length,
                },
            );
        }
        blobs.insert(b.blob.sha256, b.blob.clone());
    }
    for loc in locations.values() {
        if let std::collections::hash_map::Entry::Vacant(e) = blobs.entry(loc.blob) {
            let reused = prior.blobs.get(&loc.blob).context("prior blob missing")?;
            report.blobs_reused += 1;
            report.reused_stored_bytes += reused.stored_length;
            e.insert(reused.clone());
        }
    }
    // 4. Deterministic blob table.
    let mut blob_list: Vec<BlobRef> = blobs.into_values().collect();
    blob_list.sort_by_key(|a| a.sha256);
    let blob_index: HashMap<Hash, u32> = blob_list
        .iter()
        .enumerate()
        .map(|(i, b)| (b.sha256, i as u32))
        .collect();
    report.blobs_total = blob_list.len();
    report.total_stored_bytes = blob_list.iter().map(|b| b.stored_length).sum();
    // 5. Entries.
    let mut file_pieces_by_path: HashMap<&str, &Vec<Piece>> = HashMap::new();
    for (f, pieces) in files.iter().zip(&per_file) {
        file_pieces_by_path.insert(f.path.as_str(), pieces);
    }
    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        entries.push(match item {
            ScanItem::Dir { path } => Entry {
                path: path.clone(),
                kind: EntryKind::Dir,
                mode: 0o755,
                size: 0,
                sha256: None,
                segments: vec![],
                link_target: None,
            },
            ScanItem::Symlink { path, target } => Entry {
                path: path.clone(),
                kind: EntryKind::Symlink,
                mode: 0o777,
                size: 0,
                sha256: None,
                segments: vec![],
                link_target: Some(target.clone()),
            },
            ScanItem::File(f) => {
                let segments = file_pieces_by_path[f.path.as_str()]
                    .iter()
                    .map(|p| {
                        let loc = locations[&p.sha256];
                        Segment {
                            blob_index: blob_index[&loc.blob],
                            offset: loc.offset,
                            length: p.length,
                        }
                    })
                    .collect();
                report.install_size += f.size;
                Entry {
                    path: f.path.clone(),
                    kind: EntryKind::File,
                    mode: f.mode,
                    size: f.size,
                    sha256: Some(f.sha256),
                    segments,
                    link_target: None,
                }
            }
        });
    }
    let manifest = Manifest {
        product: spec.product,
        platform: spec.platform,
        version: spec.version.clone(),
        build_seq: spec.build_seq,
        source_commit: spec.source_commit.clone(),
        protocol_tag: spec.protocol_tag.clone(),
        save_schema_version: spec.save_schema_version,
        min_launcher_build_seq: spec.min_launcher_build_seq,
        launch: spec.launch.clone(),
        blobs: blob_list,
        entries,
        install_size: report.install_size,
        created_unix: spec.created_unix,
        pack_params: *params,
    };
    crate::manifest_codec::validate_manifest(&manifest)?;
    Ok((manifest, report))
}

fn file_pieces(f: &ScannedFile, params: &PackParams) -> Result<Vec<Piece>> {
    if f.size == 0 {
        return Ok(vec![]);
    }
    if f.size <= params.chunk_threshold {
        return Ok(vec![Piece {
            sha256: f.sha256,
            length: f.size,
            src: f.src.clone(),
            src_offset: 0,
            path: f.path.clone(),
        }]);
    }
    let data = fs::read(&f.src).with_context(|| format!("read {}", f.src.display()))?;
    anyhow::ensure!(
        sha256(&data) == f.sha256,
        "{} changed during the build",
        f.src.display()
    );
    Ok(chunk_ranges(&data, params)
        .into_iter()
        .map(|(offset, length)| Piece {
            sha256: sha256(&data[offset as usize..(offset + length) as usize]),
            length,
            src: f.src.clone(),
            src_offset: offset,
            path: f.path.clone(),
        })
        .collect())
}
