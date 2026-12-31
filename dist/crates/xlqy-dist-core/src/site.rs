//! `assemble`: build an uploadable Pages site directory from the store, and
//! the static site gates shared with `verify --site` (design §2.3, §3.6).
//!
//! The site holds only FlatBuffers envelopes (`.xsg`), opaque blobs
//! (`.xblob`), `_headers`, the `setup/` installers and the static download
//! page (`index.html` + `404.html` and its icons, put there by the deploy
//! staging step from `dist/site-template/`); it never contains a `.json` path.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};

use crate::channel_codec::decode_channel;
use crate::envelope::{parse_unverified, CHANNEL_TYPE, KEYSET_TYPE, MANIFEST_TYPE};
use crate::manifest_codec::decode_manifest;
use crate::model::{Manifest, Platform, Product};
use crate::store::{blob_rel_path, manifest_rel_path, Store};
use crate::{Hash, MIB};

/// Cloudflare Pages free plan allows 20,000 files; keep a margin.
pub const MAX_SITE_FILES: usize = 19_000;
/// Cloudflare Pages per-file limit.
pub const MAX_SITE_FILE_BYTES: u64 = 25 * MIB;

pub const HEADERS: &str = "\
/v1/blobs/*
  Cache-Control: public, max-age=31536000, immutable
  Content-Type: application/octet-stream
/v1/manifests/*
  Cache-Control: public, max-age=31536000, immutable
  Content-Type: application/octet-stream
/v1/channels/*
  Cache-Control: no-cache
  Content-Type: application/octet-stream
/v1/keys.xsg
  Cache-Control: no-cache
  Content-Type: application/octet-stream
/setup/*
  Cache-Control: public, max-age=300
  Content-Type: application/octet-stream
  Content-Disposition: attachment
/
  Cache-Control: no-cache
/index.html
  Cache-Control: no-cache
";

#[derive(Debug, Default)]
pub struct SiteStats {
    pub files: usize,
    pub total_bytes: u64,
    pub max_file_bytes: u64,
    pub max_file: String,
}

#[derive(Debug, Default)]
pub struct AssembleReport {
    pub manifests: usize,
    pub channels: usize,
    pub blobs: usize,
    pub stats: SiteStats,
}

/// Retention: manifests referenced by any channel plus the `keep_recent`
/// newest per product x platform.
pub fn assemble(store: &Store, out: &Path, keep_recent: usize) -> Result<AssembleReport> {
    ensure!(
        !out.exists(),
        "{} already exists; assemble writes a fresh site",
        out.display()
    );
    let keyset = fs::read(store.keyset_path()).context("store has no keys.xsg (run keyset)")?;
    ensure!(
        parse_unverified(&keyset)?.payload_type == KEYSET_TYPE,
        "keys.xsg is not a keyset"
    );
    let mut referenced: BTreeSet<Hash> = BTreeSet::new();
    let mut channels = Vec::new();
    for name in store.channel_names()? {
        let bytes = fs::read(store.channel_path(&name))?;
        let parsed = parse_unverified(&bytes)?;
        ensure!(
            parsed.payload_type == CHANNEL_TYPE,
            "channel {name} has wrong payload type"
        );
        let pointer = decode_channel(&parsed.payload)?;
        referenced.extend(pointer.entries.iter().map(|e| e.manifest_sha256));
        channels.push((name, bytes));
    }
    let mut by_target: BTreeMap<(Product, Platform), Vec<(u64, Hash)>> = BTreeMap::new();
    let mut manifests: BTreeMap<Hash, (Vec<u8>, Manifest)> = BTreeMap::new();
    for (sha, bytes) in store.signed_manifests()? {
        let parsed = parse_unverified(&bytes)?;
        ensure!(
            parsed.payload_type == MANIFEST_TYPE,
            "store manifest has wrong payload type"
        );
        let manifest = decode_manifest(&parsed.payload)?;
        by_target
            .entry((manifest.product, manifest.platform))
            .or_default()
            .push((manifest.build_seq, sha));
        manifests.insert(sha, (bytes, manifest));
    }
    let mut keep = referenced.clone();
    for list in by_target.values_mut() {
        list.sort_by(|a, b| b.cmp(a));
        keep.extend(list.iter().take(keep_recent).map(|(_, sha)| *sha));
    }
    for sha in &referenced {
        ensure!(
            manifests.contains_key(sha),
            "channel references missing manifest {}",
            crate::hex_hash(sha)
        );
    }
    fs::create_dir_all(out.join("v1/channels"))?;
    fs::write(out.join("v1/keys.xsg"), &keyset)?;
    for (name, bytes) in &channels {
        fs::write(out.join(format!("v1/channels/{name}.xsg")), bytes)?;
    }
    let mut blobs: BTreeSet<Hash> = BTreeSet::new();
    for sha in &keep {
        let (bytes, manifest) = &manifests[sha];
        let path = out.join(manifest_rel_path(sha));
        fs::create_dir_all(path.parent().expect("parent"))?;
        fs::write(path, bytes)?;
        blobs.extend(manifest.blobs.iter().map(|b| b.sha256));
    }
    for sha in &blobs {
        let dest = out.join(blob_rel_path(sha));
        fs::create_dir_all(dest.parent().expect("parent"))?;
        link_or_copy(&store.blob_path(sha), &dest)?;
    }
    fs::write(out.join("_headers"), HEADERS)?;
    let stats = check_site_layout(out)?;
    Ok(AssembleReport {
        manifests: keep.len(),
        channels: channels.len(),
        blobs: blobs.len(),
        stats,
    })
}

fn link_or_copy(src: &Path, dest: &Path) -> Result<()> {
    if fs::hard_link(src, dest).is_err() {
        fs::copy(src, dest).with_context(|| format!("copy {}", src.display()))?;
    }
    Ok(())
}

/// Layout gates: allow-listed paths only, no `.json`, file count and size
/// limits, and a `_headers` file with the required, JSON-free rules.
pub fn check_site_layout(site: &Path) -> Result<SiteStats> {
    let mut stats = SiteStats::default();
    for entry in walkdir::WalkDir::new(site)
        .follow_links(false)
        .sort_by_file_name()
    {
        let entry = entry?;
        if entry.depth() == 0 || entry.file_type().is_dir() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(site)?
            .to_string_lossy()
            .replace('\\', "/");
        ensure!(
            entry.file_type().is_file(),
            "site contains a non-regular file: {rel}"
        );
        if rel.to_ascii_lowercase().contains(".json") {
            bail!("site contains a JSON path: {rel}");
        }
        ensure!(allowed_site_path(&rel), "unexpected site path: {rel}");
        let size = entry.metadata()?.len();
        ensure!(
            size <= MAX_SITE_FILE_BYTES,
            "{rel} is {size} bytes, over the 25 MiB Pages limit"
        );
        stats.files += 1;
        stats.total_bytes += size;
        if size > stats.max_file_bytes {
            stats.max_file_bytes = size;
            stats.max_file = rel;
        }
    }
    ensure!(
        stats.files <= MAX_SITE_FILES,
        "site has {} files, over the {MAX_SITE_FILES} budget",
        stats.files
    );
    let headers = fs::read_to_string(site.join("_headers")).context("site has no _headers")?;
    ensure!(
        !headers.to_ascii_lowercase().contains("json"),
        "_headers mentions json"
    );
    for rule in [
        "/v1/blobs/*",
        "/v1/manifests/*",
        "/v1/channels/*",
        "/v1/keys.xsg",
    ] {
        ensure!(
            headers.lines().any(|l| l == rule),
            "_headers is missing the {rule} rule"
        );
    }
    ensure!(headers.lines().count() <= 400, "_headers too long");
    let has_index = site.join("index.html").is_file();
    // Without a top-level 404.html, Pages serves index.html with HTTP 200
    // for every missing path (SPA mode), so an absent pointer would no
    // longer be a 404.
    ensure!(
        !has_index || site.join("404.html").is_file(),
        "site has index.html but no 404.html (Pages would answer missing paths with 200)"
    );
    for page in ["index.html", "404.html"] {
        let path = site.join(page);
        if path.is_file() {
            let text = fs::read_to_string(&path).with_context(|| format!("{page} is not UTF-8"))?;
            let lower = text.to_ascii_lowercase();
            ensure!(!lower.contains("json"), "{page} mentions json");
            ensure!(
                !lower.contains("<script"),
                "{page} has a script; the page is static HTML/CSS only"
            );
            ensure!(
                !text.contains("{{"),
                "{page} has an unrendered template field"
            );
        }
    }
    Ok(stats)
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn allowed_site_path(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    match parts.as_slice() {
        ["_headers"] | ["index.html"] | ["404.html"] | ["install.sh"] | ["v1", "keys.xsg"] => true,
        ["favicon-16.png"] | ["favicon-32.png"] | ["apple-touch-icon.png"] => true,
        ["setup", name] => !name.starts_with('.'),
        ["v1", "channels", name] => name
            .strip_suffix(".xsg")
            .is_some_and(|n| crate::channel_codec::validate_channel_name(n).is_ok()),
        ["v1", "manifests", name] => name.strip_suffix(".xsg").is_some_and(is_hex64),
        ["v1", "blobs", prefix, name] => name
            .strip_suffix(".xblob")
            .is_some_and(|n| is_hex64(n) && n.starts_with(prefix) && prefix.len() == 2),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_path_fails_the_site_gate() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("_headers"), HEADERS).unwrap();
        fs::create_dir_all(dir.path().join("setup")).unwrap();
        fs::write(dir.path().join("setup/manifest.json"), b"{}").unwrap();

        // Act
        let result = check_site_layout(dir.path());

        // Assert
        assert!(result.unwrap_err().to_string().contains("JSON"));
    }

    #[test]
    fn unexpected_path_fails_the_site_gate() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("_headers"), HEADERS).unwrap();
        fs::write(dir.path().join("notes.txt"), b"x").unwrap();

        // Act
        let result = check_site_layout(dir.path());

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn oversized_file_fails_the_site_gate() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("_headers"), HEADERS).unwrap();
        fs::create_dir_all(dir.path().join("setup")).unwrap();
        let file = fs::File::create(dir.path().join("setup/big.zip")).unwrap();
        file.set_len(MAX_SITE_FILE_BYTES + 1).unwrap();

        // Act
        let result = check_site_layout(dir.path());

        // Assert
        assert!(result.unwrap_err().to_string().contains("25 MiB"));
    }

    #[test]
    fn index_without_404_fails_the_site_gate() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("_headers"), HEADERS).unwrap();
        fs::write(dir.path().join("index.html"), b"<!doctype html><p>x</p>").unwrap();

        // Act
        let result = check_site_layout(dir.path());

        // Assert
        assert!(result.unwrap_err().to_string().contains("404.html"));
    }

    #[test]
    fn static_download_page_passes_the_site_gate() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("_headers"), HEADERS).unwrap();
        fs::write(dir.path().join("index.html"), b"<!doctype html><p>x</p>").unwrap();
        fs::write(dir.path().join("404.html"), b"<!doctype html><p>404</p>").unwrap();
        for icon in ["favicon-16.png", "favicon-32.png", "apple-touch-icon.png"] {
            fs::write(dir.path().join(icon), b"png").unwrap();
        }

        // Act
        let result = check_site_layout(dir.path());

        // Assert
        assert_eq!(result.unwrap().files, 6); // _headers, two pages, three icons
    }

    #[test]
    fn download_page_with_script_fails_the_site_gate() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("_headers"), HEADERS).unwrap();
        fs::write(
            dir.path().join("index.html"),
            b"<script>fetch('/x')</script>",
        )
        .unwrap();
        fs::write(dir.path().join("404.html"), b"<p>404</p>").unwrap();

        // Act
        let result = check_site_layout(dir.path());

        // Assert
        assert!(result.unwrap_err().to_string().contains("script"));
    }
}
