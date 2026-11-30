//! Deterministic blob packing (design §3.3 切分规则).
//!
//! New pieces are ordered by (compression class, locality group, path,
//! offset) and filled into blobs up to `blob_target_decoded` (16 MiB). A blob
//! closes early at a group boundary once it is half full, so a map's or
//! sprite family's files tend to share blobs. Grouping is deliberately a
//! single replaceable function ([`group_key`]); the gameplay-aware grouping of
//! `xlqy-pages-deploy` (map / UI / profession / `image_ref` family) can be
//! dropped in later without changing the format.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use anyhow::{ensure, Context, Result};
use rayon::prelude::*;

use crate::blob::encode_blob;
use crate::model::{BlobRef, PackParams};
use crate::store::Store;
use crate::{hex_hash, sha256, Hash};

/// Compression class: already-compressed media gets a fast level, the rest
/// (JSON, binaries, WASM, WAV/BMP) a high level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    Text,
    Media,
}

const MEDIA_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "mp3", "ogg", "mp4", "m4a", "webm", "zip", "gz", "zst",
    "xz", "7z", "br", "xblob",
];

pub fn classify(path: &str) -> Class {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((_, ext)) if MEDIA_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) => {
            Class::Media
        }
        _ => Class::Text,
    }
}

/// Locality group: the file's directory, truncated to four components
/// (`content/assets/maps/<map>`, `app/Electron.app/Contents/Frameworks`).
pub fn group_key(path: &str) -> String {
    let dir = path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    dir.split('/').take(4).collect::<Vec<_>>().join("/")
}

/// One unit of content: a whole file or a FastCDC chunk of a large file.
#[derive(Clone, Debug)]
pub struct Piece {
    pub sha256: Hash,
    pub length: u64,
    pub src: PathBuf,
    pub src_offset: u64,
    pub path: String,
}

impl Piece {
    fn sort_key(&self) -> (Class, String, &[u8], u64) {
        (
            classify(&self.path),
            group_key(&self.path),
            self.path.as_bytes(),
            self.src_offset,
        )
    }
}

pub struct BlobPlan {
    pub class: Class,
    pub pieces: Vec<Piece>,
}

/// Order and group new pieces into blob plans. Pieces must be unique by
/// digest (the caller dedupes).
pub fn plan_blobs(mut pieces: Vec<Piece>, params: &PackParams) -> Vec<BlobPlan> {
    pieces.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    let mut plans: Vec<BlobPlan> = Vec::new();
    let mut size = 0u64;
    let mut group = String::new();
    for piece in pieces {
        let class = classify(&piece.path);
        let piece_group = group_key(&piece.path);
        let start_new = match plans.last() {
            None => true,
            Some(plan) => {
                plan.class != class
                    || size + piece.length > params.blob_target_decoded
                    || (piece_group != group && size >= params.blob_target_decoded / 2)
            }
        };
        if start_new {
            plans.push(BlobPlan {
                class,
                pieces: Vec::new(),
            });
            size = 0;
        }
        size += piece.length;
        group = piece_group;
        plans.last_mut().expect("plan").pieces.push(piece);
    }
    plans
}

pub struct BuiltBlob {
    pub blob: BlobRef,
    /// `(piece digest, offset in decoded blob, length)`.
    pub pieces: Vec<(Hash, u64, u64)>,
    pub newly_written: bool,
}

/// Read, compress and store every planned blob (in parallel; output order and
/// bytes are independent of thread scheduling).
pub fn build_blobs(
    plans: &[BlobPlan],
    params: &PackParams,
    store: &Store,
) -> Result<Vec<BuiltBlob>> {
    plans
        .par_iter()
        .map(|plan| build_one(plan, params, store))
        .collect()
}

fn build_one(plan: &BlobPlan, params: &PackParams, store: &Store) -> Result<BuiltBlob> {
    let total: u64 = plan.pieces.iter().map(|p| p.length).sum();
    let mut decoded = Vec::with_capacity(total as usize);
    let mut pieces = Vec::with_capacity(plan.pieces.len());
    for piece in &plan.pieces {
        let offset = decoded.len() as u64;
        read_piece(piece, &mut decoded)?;
        pieces.push((piece.sha256, offset, piece.length));
    }
    let level = match plan.class {
        Class::Text => params.zstd_level_text,
        Class::Media => params.zstd_level_media,
    };
    let (stored, blob) = encode_blob(&decoded, level)?;
    ensure!(
        blob.stored_length <= params.blob_max_stored,
        "blob {} is {} bytes, over the {} byte limit",
        hex_hash(&blob.sha256),
        blob.stored_length,
        params.blob_max_stored
    );
    let newly_written = store.put_blob(&blob.sha256, &stored)?;
    Ok(BuiltBlob {
        blob,
        pieces,
        newly_written,
    })
}

fn read_piece(piece: &Piece, out: &mut Vec<u8>) -> Result<()> {
    let mut file =
        fs::File::open(&piece.src).with_context(|| format!("open {}", piece.src.display()))?;
    file.seek(SeekFrom::Start(piece.src_offset))?;
    let start = out.len();
    out.resize(start + piece.length as usize, 0);
    file.read_exact(&mut out[start..])
        .with_context(|| format!("read {}", piece.src.display()))?;
    ensure!(
        sha256(&out[start..]) == piece.sha256,
        "{} changed during the build",
        piece.src.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(path: &str, length: u64, tag: u8) -> Piece {
        Piece {
            sha256: [tag; 32],
            length,
            src: PathBuf::new(),
            src_offset: 0,
            path: path.into(),
        }
    }

    #[test]
    fn plans_respect_target_size_and_class() {
        // Arrange
        let params = PackParams::default();
        let mib = crate::MIB;
        let pieces = vec![
            piece("content/assets/a/1.png", 6 * mib, 1),
            piece("content/assets/a/2.png", 6 * mib, 2),
            piece("content/assets/a/3.png", 6 * mib, 3),
            piece("content/data/x.json", mib, 4),
        ];

        // Act
        let plans = plan_blobs(pieces, &params);

        // Assert
        assert_eq!(plans.len(), 3);
        for plan in &plans {
            let size: u64 = plan.pieces.iter().map(|p| p.length).sum();
            assert!(size <= params.blob_target_decoded);
            assert!(plan.pieces.iter().all(|p| classify(&p.path) == plan.class));
        }
    }

    #[test]
    fn plan_order_is_independent_of_input_order() {
        // Arrange
        let params = PackParams::default();
        let a = vec![
            piece("b/x.txt", 10, 1),
            piece("a/y.txt", 10, 2),
            piece("a/x.png", 10, 3),
        ];
        let mut b = a.clone();
        b.reverse();

        // Act
        let names = |plans: Vec<BlobPlan>| -> Vec<String> {
            plans
                .into_iter()
                .flat_map(|p| p.pieces)
                .map(|p| p.path)
                .collect()
        };

        // Assert
        assert_eq!(names(plan_blobs(a, &params)), names(plan_blobs(b, &params)));
    }
}
