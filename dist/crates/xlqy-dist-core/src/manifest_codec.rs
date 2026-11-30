//! `ReleaseManifest` <-> [`Manifest`]. Decoding validates every invariant
//! the launcher relies on and fails closed.

use std::collections::HashSet;

use anyhow::{bail, ensure, Context, Result};
use flatbuffers::FlatBufferBuilder;

use crate::model::*;
use crate::paths::{resolve_through_links, validate_rel_path};
use crate::schema::xlqy::dist as fb;
use crate::Hash;

pub fn encode_manifest(m: &Manifest) -> Vec<u8> {
    let mut fbb = FlatBufferBuilder::with_capacity(m.entries.len() * 128 + 4096);
    let blobs: Vec<_> = m
        .blobs
        .iter()
        .map(|b| {
            let sha = fbb.create_vector(&b.sha256);
            let decoded = fbb.create_vector(&b.decoded_sha256);
            fb::Blob::create(
                &mut fbb,
                &fb::BlobArgs {
                    sha256: Some(sha),
                    stored_length: b.stored_length,
                    decoded_length: b.decoded_length,
                    decoded_sha256: Some(decoded),
                    codec: fb::Codec::Zstd,
                },
            )
        })
        .collect();
    let blobs = fbb.create_vector(&blobs);
    let entries: Vec<_> = m
        .entries
        .iter()
        .map(|e| {
            let path = fbb.create_string(&e.path);
            let sha = e.sha256.map(|h| fbb.create_vector(&h));
            let segments = (e.kind == EntryKind::File).then(|| {
                let segs: Vec<fb::Segment> = e
                    .segments
                    .iter()
                    .map(|s| fb::Segment::new(s.blob_index, s.offset, s.length))
                    .collect();
                fbb.create_vector(&segs)
            });
            let link = e.link_target.as_deref().map(|t| fbb.create_string(t));
            fb::Entry::create(
                &mut fbb,
                &fb::EntryArgs {
                    path: Some(path),
                    kind: fb::EntryKind(match e.kind {
                        EntryKind::File => 0,
                        EntryKind::Dir => 1,
                        EntryKind::Symlink => 2,
                    }),
                    mode: e.mode,
                    size: e.size,
                    sha256: sha,
                    segments,
                    link_target: link,
                },
            )
        })
        .collect();
    let entries = fbb.create_vector(&entries);
    let launch = m.launch.as_ref().map(|l| {
        let exe = fbb.create_string(&l.executable);
        let args: Vec<_> = l.args.iter().map(|a| fbb.create_string(a)).collect();
        let args = fbb.create_vector(&args);
        fb::LaunchSpec::create(
            &mut fbb,
            &fb::LaunchSpecArgs {
                executable: Some(exe),
                args: Some(args),
            },
        )
    });
    let p = m.pack_params;
    let pack_params = fb::PackParams::create(
        &mut fbb,
        &fb::PackParamsArgs {
            cdc_min: p.cdc_min,
            cdc_avg: p.cdc_avg,
            cdc_max: p.cdc_max,
            chunk_threshold: p.chunk_threshold,
            blob_target_decoded: p.blob_target_decoded,
            blob_max_stored: p.blob_max_stored,
            zstd_level_text: p.zstd_level_text,
            zstd_level_media: p.zstd_level_media,
        },
    );
    let version = fbb.create_string(&m.version);
    let commit = m.source_commit.as_deref().map(|c| fbb.create_string(c));
    let tag = fbb.create_vector(&m.protocol_tag);
    let root = fb::ReleaseManifest::create(
        &mut fbb,
        &fb::ReleaseManifestArgs {
            format_version: MANIFEST_FORMAT_VERSION,
            product: fb::Product(m.product.to_wire()),
            platform: fb::Platform(m.platform.to_wire()),
            version: Some(version),
            build_seq: m.build_seq,
            source_commit: commit,
            protocol_tag: Some(tag),
            save_schema_version: m.save_schema_version,
            min_launcher_build_seq: m.min_launcher_build_seq,
            launch,
            blobs: Some(blobs),
            entries: Some(entries),
            install_size: m.install_size,
            created_unix: m.created_unix,
            pack_params: Some(pack_params),
        },
    );
    fbb.finish(root, None);
    fbb.finished_data().to_vec()
}

fn hash32(v: Option<flatbuffers::Vector<u8>>, what: &str) -> Result<Hash> {
    let v = v.with_context(|| format!("missing {what}"))?;
    v.bytes()
        .try_into()
        .map_err(|_| anyhow::anyhow!("{what} must be 32 bytes"))
}

pub fn decode_manifest(bytes: &[u8]) -> Result<Manifest> {
    let opts = flatbuffers::VerifierOptions {
        max_tables: 10_000_000,
        max_apparent_size: 1 << 31,
        ..Default::default()
    };
    let root = flatbuffers::root_with_opts::<fb::ReleaseManifest>(&opts, bytes)
        .context("not a valid ReleaseManifest FlatBuffer")?;
    ensure!(
        root.format_version() == MANIFEST_FORMAT_VERSION,
        "unsupported manifest format_version {}",
        root.format_version()
    );
    let mut blobs = Vec::new();
    for b in root.blobs().context("missing blobs")? {
        ensure!(
            b.codec() == fb::Codec::Zstd,
            "unsupported blob codec {:?}",
            b.codec()
        );
        blobs.push(BlobRef {
            sha256: hash32(b.sha256(), "blob sha256")?,
            stored_length: b.stored_length(),
            decoded_length: b.decoded_length(),
            decoded_sha256: hash32(b.decoded_sha256(), "blob decoded_sha256")?,
        });
    }
    let mut entries = Vec::new();
    for e in root.entries().context("missing entries")? {
        let kind = match e.kind().0 {
            0 => EntryKind::File,
            1 => EntryKind::Dir,
            2 => EntryKind::Symlink,
            other => bail!("unknown entry kind {other}"),
        };
        let segments = e
            .segments()
            .map(|v| {
                v.iter()
                    .map(|s| Segment {
                        blob_index: s.blob_index(),
                        offset: s.offset(),
                        length: s.length(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        entries.push(Entry {
            path: e.path().to_string(),
            kind,
            mode: e.mode(),
            size: e.size(),
            sha256: e
                .sha256()
                .map(|v| hash32(Some(v), "entry sha256"))
                .transpose()?,
            segments,
            link_target: e.link_target().map(str::to_string),
        });
    }
    let launch = root.launch().map(|l| LaunchSpec {
        executable: l.executable().to_string(),
        args: l
            .args()
            .map(|a| a.iter().map(str::to_string).collect())
            .unwrap_or_default(),
    });
    let p = root.pack_params().context("missing pack_params")?;
    let manifest = Manifest {
        product: Product::from_wire(root.product().0)?,
        platform: Platform::from_wire(root.platform().0)?,
        version: root.version().to_string(),
        build_seq: root.build_seq(),
        source_commit: root.source_commit().map(str::to_string),
        protocol_tag: root
            .protocol_tag()
            .map(|t| t.bytes().to_vec())
            .unwrap_or_default(),
        save_schema_version: root.save_schema_version(),
        min_launcher_build_seq: root.min_launcher_build_seq(),
        launch,
        blobs,
        entries,
        install_size: root.install_size(),
        created_unix: root.created_unix(),
        pack_params: PackParams {
            cdc_min: p.cdc_min(),
            cdc_avg: p.cdc_avg(),
            cdc_max: p.cdc_max(),
            chunk_threshold: p.chunk_threshold(),
            blob_target_decoded: p.blob_target_decoded(),
            blob_max_stored: p.blob_max_stored(),
            zstd_level_text: p.zstd_level_text(),
            zstd_level_media: p.zstd_level_media(),
        },
    };
    validate_manifest(&manifest)?;
    Ok(manifest)
}

/// Structural invariants: sorted unique blobs and paths, valid paths, segment
/// ranges inside their blob, sizes that add up, in-tree symlink targets.
pub fn validate_manifest(m: &Manifest) -> Result<()> {
    ensure!(!m.version.is_empty(), "empty version");
    for pair in m.blobs.windows(2) {
        ensure!(pair[0].sha256 < pair[1].sha256, "blobs not sorted/unique");
    }
    for b in &m.blobs {
        ensure!(
            b.stored_length <= m.pack_params.blob_max_stored,
            "blob {} stored length {} exceeds {}",
            crate::hex_hash(&b.sha256),
            b.stored_length,
            m.pack_params.blob_max_stored
        );
    }
    for pair in m.entries.windows(2) {
        ensure!(
            pair[0].path.as_bytes() < pair[1].path.as_bytes(),
            "entries not sorted/unique at {:?}",
            pair[1].path
        );
    }
    crate::paths::check_case_collisions(m.entries.iter().map(|e| e.path.as_str()))?;
    let paths: HashSet<&str> = m.entries.iter().map(|e| e.path.as_str()).collect();
    let links: std::collections::BTreeMap<String, String> = m
        .entries
        .iter()
        .filter(|e| e.kind == EntryKind::Symlink)
        .filter_map(|e| Some((e.path.clone(), e.link_target.clone()?)))
        .collect();
    let mut install_size = 0u64;
    for e in &m.entries {
        validate_rel_path(&e.path)?;
        for ancestor in crate::paths::ancestors(&e.path) {
            ensure!(
                paths.contains(ancestor),
                "{:?} has no parent dir entry",
                e.path
            );
        }
        match e.kind {
            EntryKind::File => {
                ensure!(e.sha256.is_some(), "file {:?} has no sha256", e.path);
                ensure!(
                    e.link_target.is_none(),
                    "file {:?} has a link target",
                    e.path
                );
                ensure!(
                    e.mode & !0o777 == 0,
                    "file {:?} has mode bits {:o}",
                    e.path,
                    e.mode
                );
                let mut total = 0u64;
                for s in &e.segments {
                    let blob = m
                        .blobs
                        .get(s.blob_index as usize)
                        .with_context(|| format!("{:?} references missing blob", e.path))?;
                    let end = s.offset.checked_add(s.length).context("segment overflow")?;
                    ensure!(
                        end <= blob.decoded_length,
                        "{:?} segment past blob end",
                        e.path
                    );
                    ensure!(s.length > 0, "{:?} has an empty segment", e.path);
                    total += s.length;
                }
                ensure!(
                    total == e.size,
                    "{:?} segments sum {total} != size {}",
                    e.path,
                    e.size
                );
                install_size += e.size;
            }
            EntryKind::Dir => {
                ensure!(
                    e.segments.is_empty() && e.size == 0,
                    "dir {:?} has content",
                    e.path
                );
            }
            EntryKind::Symlink => {
                let target = e.link_target.as_deref().context("symlink without target")?;
                let resolved = resolve_through_links(&e.path, target, &links)?;
                ensure!(
                    paths.contains(resolved.as_str()) && !links.contains_key(&resolved),
                    "symlink {:?} -> {target:?} points outside the manifest",
                    e.path
                );
            }
        }
    }
    ensure!(install_size == m.install_size, "install_size mismatch");
    Ok(())
}
