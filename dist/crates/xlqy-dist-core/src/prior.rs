//! Incremental reuse (design §3.7 "增量打包"): index every piece (whole small
//! file or FastCDC chunk) of previous manifests by content SHA-256, so a new
//! build references the existing blob instead of packing the bytes again.

use std::collections::{BTreeMap, HashMap};

use anyhow::{ensure, Result};
use rayon::prelude::*;

use crate::model::{BlobRef, EntryKind, Manifest};
use crate::store::Store;
use crate::{sha256, Hash};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceLoc {
    pub blob: Hash,
    pub offset: u64,
    pub length: u64,
}

#[derive(Default)]
pub struct PriorIndex {
    pub blobs: HashMap<Hash, BlobRef>,
    pub pieces: HashMap<Hash, PieceLoc>,
}

impl PriorIndex {
    /// Build the index. Whole-file single segments are indexed by the file
    /// digest; chunked files need their blobs decoded from `store` to hash
    /// each segment.
    pub fn from_manifests(manifests: &[Manifest], store: &Store) -> Result<Self> {
        let mut index = Self::default();
        for m in manifests {
            ensure!(
                m.pack_params == crate::model::PackParams::default(),
                "previous manifest {} uses different pack params; full rebuild required",
                m.version
            );
            let mut decode: BTreeMap<u32, Vec<(u64, u64)>> = BTreeMap::new();
            for blob in &m.blobs {
                index.blobs.insert(blob.sha256, blob.clone());
            }
            for e in m.entries.iter().filter(|e| e.kind == EntryKind::File) {
                if let ([seg], Some(sha)) = (e.segments.as_slice(), e.sha256) {
                    if seg.length == e.size {
                        let blob = m.blobs[seg.blob_index as usize].sha256;
                        index.pieces.entry(sha).or_insert(PieceLoc {
                            blob,
                            offset: seg.offset,
                            length: seg.length,
                        });
                        continue;
                    }
                }
                for seg in &e.segments {
                    decode
                        .entry(seg.blob_index)
                        .or_default()
                        .push((seg.offset, seg.length));
                }
            }
            let hashed: Vec<(Hash, PieceLoc)> = decode
                .into_par_iter()
                .map(|(blob_index, segments)| {
                    let blob = &m.blobs[blob_index as usize];
                    let bytes = store.read_blob(blob)?;
                    Ok(segments
                        .into_iter()
                        .map(|(offset, length)| {
                            let slice = &bytes[offset as usize..(offset + length) as usize];
                            let loc = PieceLoc {
                                blob: blob.sha256,
                                offset,
                                length,
                            };
                            (sha256(slice), loc)
                        })
                        .collect::<Vec<_>>())
                })
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
            for (sha, loc) in hashed {
                index.pieces.entry(sha).or_insert(loc);
            }
        }
        Ok(index)
    }
}
