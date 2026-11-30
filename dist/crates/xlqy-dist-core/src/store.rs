//! Release-machine dist store (design §6.3), kept outside the repository:
//!
//! ```text
//! <store>/blobs/<aa>/<sha>.xblob      immutable, content addressed
//! <store>/pending/<product>-<platform>-<build_seq>.xrm   unsigned manifests
//! <store>/manifests/<sha>.xsg         signed manifests
//! <store>/channels/<name>.xsg (+ history/<name>-<seq>.xsg)
//! <store>/keys.xsg
//! ```

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::model::{BlobRef, Platform, Product};
use crate::{hex_hash, Hash};

pub struct Store {
    pub root: PathBuf,
}

/// Site/CDN-relative path of a blob.
pub fn blob_rel_path(sha: &Hash) -> String {
    let hex = hex_hash(sha);
    format!("v1/blobs/{}/{hex}.xblob", &hex[..2])
}

/// Site/CDN-relative path of a signed manifest.
pub fn manifest_rel_path(sha: &Hash) -> String {
    format!("v1/manifests/{}.xsg", hex_hash(sha))
}

impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        for sub in ["blobs", "pending", "manifests", "channels/history"] {
            fs::create_dir_all(root.join(sub))
                .with_context(|| format!("create store dir {}", root.join(sub).display()))?;
        }
        Ok(Self {
            root: root.to_path_buf(),
        })
    }

    pub fn blob_path(&self, sha: &Hash) -> PathBuf {
        let hex = hex_hash(sha);
        self.root
            .join("blobs")
            .join(&hex[..2])
            .join(format!("{hex}.xblob"))
    }

    /// Store blob bytes; returns false when an identical blob already exists.
    pub fn put_blob(&self, sha: &Hash, stored: &[u8]) -> Result<bool> {
        let path = self.blob_path(sha);
        if path.is_file() && fs::metadata(&path)?.len() == stored.len() as u64 {
            return Ok(false);
        }
        write_atomic(&path, stored)?;
        Ok(true)
    }

    /// Read, verify and decode one blob.
    pub fn read_blob(&self, blob: &BlobRef) -> Result<Vec<u8>> {
        let path = self.blob_path(&blob.sha256);
        let stored = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        crate::blob::decode_blob(&stored, blob)
    }

    pub fn pending_path(&self, product: Product, platform: Platform, build_seq: u64) -> PathBuf {
        self.root.join("pending").join(format!(
            "{}-{}-{build_seq}.xrm",
            product.as_str(),
            platform.as_str()
        ))
    }

    pub fn manifest_path(&self, sha: &Hash) -> PathBuf {
        self.root
            .join("manifests")
            .join(format!("{}.xsg", hex_hash(sha)))
    }

    /// Store a signed manifest under its SHA-256.
    pub fn put_manifest(&self, signed: &[u8]) -> Result<Hash> {
        let sha = crate::sha256(signed);
        write_atomic(&self.manifest_path(&sha), signed)?;
        Ok(sha)
    }

    /// All signed manifests as `(sha256, bytes)`, sorted by digest.
    pub fn signed_manifests(&self) -> Result<Vec<(Hash, Vec<u8>)>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(self.root.join("manifests"))? {
            let path = entry?.path();
            if path.extension().and_then(|e| e.to_str()) != Some("xsg") {
                continue;
            }
            let bytes = fs::read(&path)?;
            out.push((crate::sha256(&bytes), bytes));
        }
        out.sort_by_key(|a| a.0);
        Ok(out)
    }

    pub fn channel_path(&self, name: &str) -> PathBuf {
        self.root.join("channels").join(format!("{name}.xsg"))
    }

    pub fn channel_history_path(&self, name: &str, seq: u64) -> PathBuf {
        self.root
            .join("channels/history")
            .join(format!("{name}-{seq}.xsg"))
    }

    pub fn keyset_path(&self) -> PathBuf {
        self.root.join("keys.xsg")
    }

    /// Names of all current channel pointers.
    pub fn channel_names(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(self.root.join("channels"))? {
            let path = entry?.path();
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("xsg") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    names.push(stem.to_string());
                }
            }
        }
        names.sort();
        Ok(names)
    }
}

/// Write via a temporary sibling, fsync, then rename (atomic replace).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("path has no parent")?;
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        ".{}.tmp-{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        std::process::id()
    ));
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, path).with_context(|| format!("rename into {}", path.display()))?;
    Ok(())
}
