//! Offline payloads ("完整版", `docs/offline-bundle.md`): the part of a
//! published site one platform needs, laid out exactly like the site, so a
//! Setup can install the launcher and the game without the CDN.
//!
//! ```text
//! xlqy-payload/
//!   XLQY-PAYLOAD.txt                 marker (key=value text, NOT trusted)
//!   v1/keys.xsg                      root-signed key set, byte-exact from the site
//!   v1/channels/<channel>.xsg        release-signed channel pointer, byte-exact
//!   v1/manifests/<sha256>.xsg        the game + launcher manifests it names
//!   v1/blobs/<aa>/<sha256>.xblob     every blob those two manifests reference
//! ```
//!
//! Nothing here is trusted because of where it came from: the launcher
//! verifies the payload's chain with its compiled-in root keys and every
//! blob against the signed manifest digests, exactly as for the CDN. The
//! marker only says which channel file to read and lets the launcher
//! recognise the directory; a wrong marker can at worst make the launcher
//! ignore the payload.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};

use crate::blob::decode_blob;
use crate::channel_codec::{decode_channel, decode_keyset, validate_channel_name};
use crate::envelope::{open, TrustedKeys, CHANNEL_TYPE, KEYSET_TYPE, MANIFEST_TYPE};
use crate::manifest_codec::decode_manifest;
use crate::model::{BlobRef, ChannelEntry, ChannelPointer, EntryKind, Manifest, Platform, Product};
use crate::site_verify::verify_payload;
use crate::store::{blob_rel_path, manifest_rel_path};
use crate::{hex_hash, sha256, Hash};

/// First line of [`MARKER_FILE`].
pub const PAYLOAD_FORMAT: &str = "xlqy-offline-payload-1";
/// Marker at the top of a payload directory.
pub const MARKER_FILE: &str = "XLQY-PAYLOAD.txt";
/// Directory name of a payload inside a bundle (next to the Windows Setup
/// exe; inside `Contents/Resources` of the macOS Setup app).
pub const PAYLOAD_DIR: &str = "xlqy-payload";

/// What the marker says (informational; see the module docs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    pub channel: String,
    pub platform: Platform,
    pub game_build_seq: u64,
    pub game_version: String,
    pub launcher_build_seq: u64,
    pub launcher_version: String,
}

pub fn encode_marker(m: &Marker) -> String {
    format!(
        "format={PAYLOAD_FORMAT}\nchannel={}\nplatform={}\ngame_build_seq={}\ngame_version={}\nlauncher_build_seq={}\nlauncher_version={}\n",
        m.channel,
        m.platform.as_str(),
        m.game_build_seq,
        m.game_version,
        m.launcher_build_seq,
        m.launcher_version
    )
}

/// Parse a marker. Unknown formats, unknown or repeated keys and missing
/// keys fail closed (the launcher then ignores the payload).
pub fn decode_marker(text: &str) -> Result<Marker> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty());
    ensure!(
        lines.next() == Some(&format!("format={PAYLOAD_FORMAT}")),
        "not an {PAYLOAD_FORMAT} marker"
    );
    let mut fields: BTreeMap<&str, &str> = BTreeMap::new();
    for line in lines {
        let (key, value) = line.split_once('=').context("marker line without '='")?;
        match key {
            "channel" | "platform" | "game_build_seq" | "game_version" | "launcher_build_seq"
            | "launcher_version" => {}
            other => bail!("unknown marker key {other:?}"),
        }
        ensure!(
            fields.insert(key, value).is_none(),
            "repeated marker key {key:?}"
        );
    }
    let get = |k: &str| {
        fields
            .get(k)
            .copied()
            .with_context(|| format!("marker has no {k}"))
    };
    let channel = get("channel")?.to_string();
    validate_channel_name(&channel)?;
    Ok(Marker {
        channel,
        platform: Platform::parse(get("platform")?)?,
        game_build_seq: get("game_build_seq")?.parse().context("game_build_seq")?,
        game_version: get("game_version")?.to_string(),
        launcher_build_seq: get("launcher_build_seq")?
            .parse()
            .context("launcher_build_seq")?,
        launcher_version: get("launcher_version")?.to_string(),
    })
}

pub fn read_marker(dir: &Path) -> Result<Marker> {
    let path = dir.join(MARKER_FILE);
    let text = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    decode_marker(&text).with_context(|| format!("marker {}", path.display()))
}

/// One product's verified channel entry and manifest.
#[derive(Clone, Debug)]
pub struct Selected {
    pub entry: ChannelEntry,
    pub manifest_bytes: Vec<u8>,
    pub manifest: Manifest,
}

/// The verified chain of `channel` in a site (or payload) directory.
#[derive(Clone, Debug)]
pub struct Chain {
    pub keyset_bytes: Vec<u8>,
    pub pointer_bytes: Vec<u8>,
    pub pointer: ChannelPointer,
    release_keys: TrustedKeys,
}

/// Verify `v1/keys.xsg` with `roots` and `v1/channels/<channel>.xsg` with
/// the release keys it lists.
pub fn read_chain(dir: &Path, roots: &TrustedKeys, channel: &str) -> Result<Chain> {
    validate_channel_name(channel)?;
    let keyset_bytes = fs::read(dir.join("v1/keys.xsg")).context("no v1/keys.xsg")?;
    let keyset = decode_keyset(&open(&keyset_bytes, KEYSET_TYPE, roots).context("keys.xsg")?)?;
    let release_keys = keyset.trusted()?;
    let pointer_bytes = fs::read(dir.join(format!("v1/channels/{channel}.xsg")))
        .with_context(|| format!("no v1/channels/{channel}.xsg"))?;
    let pointer = decode_channel(
        &open(&pointer_bytes, CHANNEL_TYPE, &release_keys)
            .with_context(|| format!("channel {channel}"))?,
    )?;
    ensure!(
        pointer.channel == channel,
        "channel file {channel} holds {:?}",
        pointer.channel
    );
    Ok(Chain {
        keyset_bytes,
        pointer_bytes,
        pointer,
        release_keys,
    })
}

impl Chain {
    /// The payload of `bytes`, signed by the release keys of this chain.
    pub fn open(&self, bytes: &[u8], payload_type: &str) -> Result<Vec<u8>> {
        open(bytes, payload_type, &self.release_keys)
    }

    /// The channel's `product` × `platform` build with its verified manifest.
    pub fn select(&self, dir: &Path, product: Product, platform: Platform) -> Result<Selected> {
        let entry = self
            .pointer
            .entries
            .iter()
            .find(|e| e.product == product && e.platform == platform)
            .cloned()
            .with_context(|| {
                format!(
                    "channel {} has no {} build for {}",
                    self.pointer.channel,
                    product.as_str(),
                    platform.as_str()
                )
            })?;
        let rel = manifest_rel_path(&entry.manifest_sha256);
        let manifest_bytes = fs::read(dir.join(&rel)).with_context(|| format!("no {rel}"))?;
        ensure!(
            manifest_bytes.len() as u64 == entry.manifest_length
                && sha256(&manifest_bytes) == entry.manifest_sha256,
            "{rel}: digest/length mismatch"
        );
        let manifest = decode_manifest(&open(&manifest_bytes, MANIFEST_TYPE, &self.release_keys)?)?;
        ensure!(
            (
                manifest.product,
                manifest.platform,
                manifest.build_seq,
                manifest.version.as_str()
            ) == (
                entry.product,
                entry.platform,
                entry.build_seq,
                entry.version.as_str()
            ),
            "{rel} does not match its channel entry"
        );
        Ok(Selected {
            entry,
            manifest_bytes,
            manifest,
        })
    }
}

#[derive(Clone, Debug)]
pub struct PayloadReport {
    pub marker: Marker,
    pub dir: PathBuf,
    pub blobs: usize,
    pub blob_bytes: u64,
    /// Files in the payload (blobs + keys + pointer + manifests + marker).
    pub files: usize,
    pub total_bytes: u64,
    /// Blobs hard-linked from the site instead of copied.
    pub linked: usize,
    /// Installed size of the game build.
    pub game_install_size: u64,
}

/// Copy the `channel`'s game + launcher builds for `platform` from an
/// assembled `site` into a new payload directory `out` (which must not
/// exist). Blobs are hard-linked when `site` and `out` share a volume.
/// Every input is verified first, and the finished payload again in full
/// ([`verify_payload`]: signatures, blob digests, every file digest).
pub fn make_payload(
    site: &Path,
    out: &Path,
    roots: &TrustedKeys,
    channel: &str,
    platform: Platform,
) -> Result<PayloadReport> {
    ensure!(!out.exists(), "{} already exists", out.display());
    let chain = read_chain(site, roots, channel)?;
    let game = chain.select(site, Product::Game, platform)?;
    let launcher = chain.select(site, Product::Launcher, platform)?;
    let partial = out.with_file_name(format!(
        ".{}.partial-{}",
        out.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("payload"),
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&partial);
    let result = (|| -> Result<PayloadReport> {
        let put = |rel: &str, bytes: &[u8]| -> Result<()> {
            let path = partial.join(rel);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(&path, bytes).with_context(|| format!("write {}", path.display()))
        };
        put("v1/keys.xsg", &chain.keyset_bytes)?;
        put(&format!("v1/channels/{channel}.xsg"), &chain.pointer_bytes)?;
        for s in [&game, &launcher] {
            put(
                &manifest_rel_path(&s.entry.manifest_sha256),
                &s.manifest_bytes,
            )?;
        }
        let mut blobs: BTreeMap<Hash, BlobRef> = BTreeMap::new();
        for s in [&game, &launcher] {
            for b in &s.manifest.blobs {
                blobs.insert(b.sha256, b.clone());
            }
        }
        let mut linked = 0;
        let mut blob_bytes = 0;
        for (sha, blob) in &blobs {
            let rel = blob_rel_path(sha);
            let src = site.join(&rel);
            ensure!(
                file_digest(&src)? == (blob.stored_length, *sha),
                "{rel}: stored length/sha256 mismatch in the site"
            );
            let dst = partial.join(&rel);
            fs::create_dir_all(dst.parent().unwrap())?;
            if fs::hard_link(&src, &dst).is_ok() {
                linked += 1;
            } else {
                fs::copy(&src, &dst).with_context(|| format!("copy {rel}"))?;
            }
            blob_bytes += blob.stored_length;
        }
        let marker = Marker {
            channel: channel.to_string(),
            platform,
            game_build_seq: game.manifest.build_seq,
            game_version: game.manifest.version.clone(),
            launcher_build_seq: launcher.manifest.build_seq,
            launcher_version: launcher.manifest.version.clone(),
        };
        ensure!(
            ![&marker.game_version, &marker.launcher_version]
                .iter()
                .any(|v| v.contains(['\n', '\r'])),
            "version strings must not contain line breaks"
        );
        put(MARKER_FILE, encode_marker(&marker).as_bytes())?;
        let verified =
            verify_payload(&partial, roots, platform).context("verify the new payload")?;
        ensure!(verified.blobs == blobs.len(), "payload blob count mismatch");
        let (files, total_bytes) = tree_size(&partial)?;
        Ok(PayloadReport {
            marker,
            dir: out.to_path_buf(),
            blobs: blobs.len(),
            blob_bytes,
            files,
            total_bytes,
            linked,
            game_install_size: game.manifest.install_size,
        })
    })();
    match result {
        Ok(report) => {
            fs::rename(&partial, out).with_context(|| format!("move into {}", out.display()))?;
            Ok(report)
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&partial);
            Err(e)
        }
    }
}

/// (length, SHA-256) of a file, streamed.
pub fn file_digest(path: &Path) -> Result<(u64, Hash)> {
    let mut file = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut len = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        len += n as u64;
    }
    Ok((len, hasher.finalize().into()))
}

fn tree_size(dir: &Path) -> Result<(usize, u64)> {
    let mut files = 0;
    let mut bytes = 0;
    for entry in walkdir::WalkDir::new(dir) {
        let entry = entry?;
        if entry.file_type().is_file() {
            files += 1;
            bytes += entry.metadata()?.len();
        }
    }
    Ok((files, bytes))
}

/// Write the files of `manifest` (whose blobs are under `dir`, site layout)
/// into a new directory `out`, checking every file's SHA-256. Used by the
/// bundle tool to take the Setup program out of the payload's own signed
/// launcher build, so the Setup is byte-for-byte the published launcher.
pub fn extract(dir: &Path, manifest: &Manifest, out: &Path) -> Result<()> {
    ensure!(!out.exists(), "{} already exists", out.display());
    fs::create_dir_all(out)?;
    let target = |rel: &str| rel.split('/').fold(out.to_path_buf(), |p, c| p.join(c));
    for e in &manifest.entries {
        let path = target(&e.path);
        match e.kind {
            EntryKind::Dir => fs::create_dir_all(&path)?,
            EntryKind::File => {
                fs::File::create(&path)?.set_len(e.size)?;
            }
            EntryKind::Symlink => {
                let link = e.link_target.as_deref().context("symlink without target")?;
                #[cfg(unix)]
                std::os::unix::fs::symlink(link, &path)?;
                #[cfg(not(unix))]
                bail!(
                    "cannot create symlink {} -> {link} on this platform",
                    e.path
                );
            }
        }
    }
    // (entry, offset in file, offset in decoded blob, length) per blob.
    let mut work: BTreeMap<u32, Vec<(usize, u64, u64, u64)>> = BTreeMap::new();
    for (i, e) in manifest.entries.iter().enumerate() {
        let mut at = 0;
        for s in &e.segments {
            work.entry(s.blob_index)
                .or_default()
                .push((i, at, s.offset, s.length));
            at += s.length;
        }
    }
    for (blob_index, segs) in work {
        let blob = &manifest.blobs[blob_index as usize];
        let stored = fs::read(dir.join(blob_rel_path(&blob.sha256)))
            .with_context(|| format!("blob {}", hex_hash(&blob.sha256)))?;
        let decoded = decode_blob(&stored, blob)?;
        for (i, at, offset, length) in segs {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .open(target(&manifest.entries[i].path))?;
            f.seek(SeekFrom::Start(at))?;
            f.write_all(&decoded[offset as usize..(offset + length) as usize])?;
        }
    }
    for e in manifest
        .entries
        .iter()
        .filter(|e| e.kind == EntryKind::File)
    {
        let path = target(&e.path);
        let (len, sha) = file_digest(&path)?;
        ensure!(
            Some(sha) == e.sha256 && len == e.size,
            "{}: extracted bytes do not match the manifest",
            e.path
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = if e.mode & 0o111 != 0 { 0o755 } else { 0o644 };
            fs::set_permissions(&path, fs::Permissions::from_mode(mode))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker() -> Marker {
        Marker {
            channel: "stable".into(),
            platform: Platform::WindowsX64,
            game_build_seq: 9,
            game_version: "0.7.0".into(),
            launcher_build_seq: 3,
            launcher_version: "0.3.0".into(),
        }
    }

    #[test]
    fn marker_round_trips() {
        // Arrange
        let m = marker();

        // Act
        let back = decode_marker(&encode_marker(&m)).unwrap();

        // Assert
        assert_eq!(back, m);
    }

    #[test]
    fn marker_with_bom_and_crlf_is_accepted() {
        // Arrange
        let text = format!("\u{feff}{}", encode_marker(&marker()).replace('\n', "\r\n"));

        // Act
        let back = decode_marker(&text).unwrap();

        // Assert
        assert_eq!(back, marker());
    }

    #[test]
    fn marker_with_unknown_key_fails_closed() {
        // Arrange
        let text = format!("{}trust_local_files=1\n", encode_marker(&marker()));

        // Act
        let result = decode_marker(&text);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn marker_with_unknown_format_fails_closed() {
        // Arrange
        let text = encode_marker(&marker()).replace(PAYLOAD_FORMAT, "xlqy-offline-payload-2");

        // Act
        let result = decode_marker(&text);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn marker_with_bad_channel_name_fails_closed() {
        // Arrange
        let text = encode_marker(&marker()).replace("channel=stable", "channel=../x");

        // Act
        let result = decode_marker(&text);

        // Assert
        assert!(result.is_err());
    }
}
