//! Install / update transaction (design §4.5):
//!
//! 1. journal `begin <target>` (durable)
//! 2. staging tree: reuse unchanged files by content hash (clonefile /
//!    hard link / copy), download + write the rest
//! 3. full SHA-256 verification of staging (bad reused files are re-fetched)
//! 4. `rename(staging/<n>, versions/<n>)`
//! 5. durable atomic write of `installed.xst` — **the only commit point**
//! 6. clear journal, clean up (keep previous for rollback, keep in-use dirs)
//!
//! A crash anywhere leaves either the old or the new version current;
//! [`crate::recovery::recover_locked`] tidies up on the next start.

use std::collections::BTreeSet;
use std::fs;

use anyhow::Result;
use xlqy_dist_core::model::{EntryKind, Manifest, Platform, Product};
use xlqy_dist_core::trust::TrustState;

use crate::download::{download_blobs_tiered, DownloadOptions};
use crate::error::{fail, Classify, Kind};
use crate::fault;
use crate::fsutil::{free_space, remove_file, remove_tree, rename_retry, sync_dir, write_durable};
use crate::journal::{self, Journal};
use crate::launch::CONTENT_SUBDIR;
use crate::layout::Layout;
use crate::location::gb;
use crate::materialize::{
    finish_tree, local_path, plan, prepare_tree, write_from_blobs, write_local_segments,
    LocalIndex,
};
use crate::progress::{Phase, Progress};
use crate::recovery::{cleanup, load_manifest, recover_locked};
use crate::remote::Release;
use crate::running::{running_versions, LauncherLock};
use crate::state::{self, InstallState, Installed};
use crate::transport::Transport;
use crate::verify::verify_tree;

#[derive(Clone, Debug)]
pub struct InstallOptions {
    pub download: DownloadOptions,
    pub threads: usize,
    pub launcher_build_seq: u64,
    pub product: Product,
    pub platform: Platform,
    pub channel: String,
}

#[derive(Clone, Debug, Default)]
pub struct InstallReport {
    pub from: Option<u64>,
    pub to: u64,
    pub up_to_date: bool,
    pub blobs_needed: usize,
    pub blobs_from_cache: usize,
    pub blobs_fetched: usize,
    pub bytes_fetched: u64,
    /// Blobs taken (verified) from an offline payload instead of the network.
    pub blobs_seeded: usize,
    pub bytes_seeded: u64,
    /// Payload blobs that did not match the manifest (fetched instead).
    pub seed_rejected: usize,
    pub files_reused: usize,
    pub files_written: usize,
    pub refetched_after_verify: usize,
    /// Segments of changed chunked files copied from installed files.
    pub segments_local: usize,
    pub reuse_methods: Vec<(String, usize)>,
    /// A game window was running (an install is then refused, 多开 §4.7;
    /// only an up-to-date check reports this).
    pub game_running: bool,
}

pub fn install(
    layout: &Layout,
    transport: &dyn Transport,
    release: &Release,
    trust: &TrustState,
    opts: &InstallOptions,
    progress: &Progress,
) -> Result<InstallReport> {
    let _lock = LauncherLock::acquire(layout)?;
    recover_locked(layout)?;
    let result = install_locked(layout, transport, release, trust, opts, progress);
    if result.is_err() {
        progress.set_phase(Phase::Failed);
        // Roll the open transaction back now (finished blobs stay cached).
        if let Err(e) = recover_locked(layout) {
            layout.log(&format!("rollback after failure: {e:#}"));
        }
    }
    result
}

fn install_locked(
    layout: &Layout,
    transport: &dyn Transport,
    release: &Release,
    trust: &TrustState,
    opts: &InstallOptions,
    progress: &Progress,
) -> Result<InstallReport> {
    let m = &release.manifest;
    let seq = m.build_seq;
    let mut st = state::load(&layout.state_file())?
        .unwrap_or_else(|| InstallState::empty(opts.product, opts.platform, &opts.channel));
    let mut report = InstallReport {
        from: st.current.as_ref().map(|c| c.build_seq),
        to: seq,
        game_running: !running_versions(layout).is_empty(),
        ..Default::default()
    };
    if (m.product, m.platform) != (opts.product, opts.platform) || st.product != opts.product {
        return Err(fail(
            Kind::Config,
            format!(
                "{} root cannot install a {} {} manifest",
                st.product.as_str(),
                m.product.as_str(),
                m.platform.as_str()
            ),
        ));
    }
    if m.min_launcher_build_seq > opts.launcher_build_seq {
        return Err(fail(
            Kind::LauncherTooOld,
            format!(
                "build {seq} needs launcher build {} (this is {})",
                m.min_launcher_build_seq, opts.launcher_build_seq
            ),
        ));
    }
    if let Some(cur) = &st.current {
        if cur.build_seq == seq && cur.manifest_sha256 == release.manifest_sha256 {
            st.trust = trust.clone();
            state::save(&layout.state_file(), &st)?;
            report.up_to_date = true;
            return Ok(report);
        }
        if cur.build_seq == seq {
            return Err(fail(Kind::Signature, format!("two manifests claim build {seq}")));
        }
        if seq < cur.build_seq && !release.entry.allow_downgrade {
            return Err(fail(
                Kind::Downgrade,
                format!("channel offers {seq}, installed {}", cur.build_seq),
            ));
        }
    }
    // Nothing is installed while any game window runs (多开, design §4.7):
    // the player quits every window first. A check that finds the install
    // up to date (above) still succeeds.
    if report.game_running {
        return Err(fail(Kind::GameRunning, format!("cannot install build {seq} while the game is running")));
    }
    // Index installed trees for reuse. An old `previous` that is the
    // target itself is rebuilt from scratch (it may be stale).
    let mut index = LocalIndex::default();
    let mut older = Vec::new();
    for v in [&st.current, &st.previous].into_iter().flatten() {
        let dir = layout.version_dir(v.build_seq);
        if v.build_seq == seq {
            if running_versions(layout).contains(&seq) {
                return Err(fail(Kind::GameRunning, format!("version {seq} is running")));
            }
            remove_tree(&dir)?;
            continue;
        }
        if dir.is_dir() {
            if let Ok(old) = load_manifest(layout, v) {
                index.add(&dir, &old);
                older.push((dir, old));
            }
        }
    }
    write_durable(&layout.manifest_file(&release.manifest_sha256), &release.manifest_bytes)
        .kind(Kind::Permission)?;
    journal::begin(
        &layout.journal(),
        &Journal {
            build_seq: seq,
            manifest_sha256: release.manifest_sha256,
        },
    )?;
    fault::hit("after-journal");
    let staging = layout.staging_dir(seq);
    remove_tree(&staging)?;
    let p = plan(m, &index);
    let blobs = p.blobs(m);
    check_space(layout, m, &p.fetch, &blobs)?;
    report.files_reused = p.reuse.len();
    report.files_written = p.fetch.len();
    report.segments_local = p.local.len();
    progress.set_phase(Phase::Writing);
    let methods = prepare_tree(&staging, m, &p)?;
    report.reuse_methods = methods.iter().map(|(k, n)| (k.name().to_string(), *n)).collect();

    progress.set_phase(Phase::Downloading);
    let log = |line: &str| layout.log(line);
    let stats = download_blobs_tiered(
        transport,
        &release.tiers(),
        &layout.blob_cache(),
        &blobs,
        &opts.download,
        progress,
        &log,
    )?;
    report.blobs_needed = stats.needed;
    report.blobs_from_cache = stats.from_cache;
    report.blobs_fetched = stats.fetched.len();
    report.bytes_fetched = stats.bytes_fetched;
    report.blobs_seeded = stats.seeded;
    report.bytes_seeded = stats.seeded_bytes;
    report.seed_rejected = stats.seed_rejected;
    progress.set_phase(Phase::Writing);
    write_local_segments(&staging, m, &p.local)?;
    write_from_blobs(&staging, m, &p.fetch, &p.local, &layout.blob_cache(), opts.threads)?;

    progress.set_phase(Phase::Verifying);
    progress.reset(m.install_size, 0);
    let bad = verify_tree(&staging, m, true, opts.threads, Some(progress));
    if !bad.is_empty() {
        // Reused local files that turned out corrupt: fetch them instead.
        let refetch: BTreeSet<usize> = bad.iter().map(|b| b.index).collect();
        // Only files built from local bytes may be retried from blobs.
        let from_local = |i: &usize| p.reuse.contains_key(i) || p.local.keys().any(|k| k.0 == *i);
        if !refetch.iter().all(from_local) {
            let first = bad.iter().find(|b| !from_local(&b.index)).unwrap();
            return Err(fail(
                Kind::Integrity,
                format!("{}: {} after writing", first.path, first.reason),
            ));
        }
        report.refetched_after_verify = refetch.len();
        refetch_files(layout, transport, release, opts, progress, &staging, &refetch)?;
    }
    // The game cannot show the world without these: any failure here fails
    // the install.
    crate::xbp::make_for_update(&staging, m, &older, opts.threads, progress, &log)?;
    // The verified tree: convert the sprite sheets to XSF sprite packs
    // once here instead of decoding PNG sheets in every game session
    // (xsf/mod.rs; only a cancel stops the install), unless an installed
    // version has the same.
    crate::packs::carry_over(&staging, m, &older, &log);
    crate::xsf::optimize_missing(&staging, opts.threads, progress, &log)?;
    // And the small images the client reads at startup into a few packs
    // (xsb/mod.rs; only a cancel stops the install).
    crate::xsb::pack_version(&staging, progress, &log)?;
    finish_tree(&staging, m)?;

    progress.set_phase(Phase::Committing);
    fault::hit("before-rename");
    let target = layout.version_dir(seq);
    remove_tree(&target)?;
    fs::create_dir_all(layout.versions())?;
    // A scanner that is still reading freshly written files makes Windows
    // refuse the directory rename for a while ("access denied").
    rename_retry(&staging, &target).kind(Kind::Permission)?;
    sync_dir(&layout.versions());
    fault::hit("after-rename");
    if crate::xsb::has_assets(&target) {
        crate::packs::check_all_next(layout, "a new version");
    }
    let installed = Installed {
        build_seq: seq,
        version: m.version.clone(),
        manifest_sha256: release.manifest_sha256,
    };
    st.previous = st.current.take().filter(|c| c.build_seq != seq);
    st.current = Some(installed);
    st.trust = trust.clone();
    st.channel = opts.channel.clone();
    st.updated_unix = crate::now_unix();
    state::save(&layout.state_file(), &st)?; // commit point
    fault::hit("after-commit");
    journal::clear(&layout.journal())?;
    // Committed: tidying up can no longer fail the update.
    if let Err(e) = cleanup(layout, &st) {
        layout.log(&format!("cleanup after installing {seq}: {e:#}"));
    }
    progress.set_phase(Phase::Done);
    layout.log(&format!(
        "installed {seq} (from {:?}): fetched {} blobs / {} bytes, seeded {} blobs / {} bytes ({} rejected), reused {} files",
        report.from,
        report.blobs_fetched,
        report.bytes_fetched,
        report.blobs_seeded,
        report.bytes_seeded,
        report.seed_rejected,
        report.files_reused
    ));
    Ok(report)
}

/// The blobs that an install of `m` takes from elsewhere than the installed
/// versions.
pub(crate) fn needed_blobs(layout: &Layout, m: &Manifest) -> Result<Vec<xlqy_dist_core::model::BlobRef>> {
    let st = state::load(&layout.state_file())?;
    let mut index = LocalIndex::default();
    for v in st.iter().flat_map(|s| [&s.current, &s.previous]).flatten().filter(|v| v.build_seq != m.build_seq) {
        let dir = layout.version_dir(v.build_seq);
        if let Some(old) = load_manifest(layout, v).ok().filter(|_| dir.is_dir()) {
            index.add(&dir, &old);
        }
    }
    Ok(plan(m, &index).blobs(m))
}

fn refetch_files(
    layout: &Layout,
    transport: &dyn Transport,
    release: &Release,
    opts: &InstallOptions,
    progress: &Progress,
    staging: &std::path::Path,
    files: &BTreeSet<usize>,
) -> Result<()> {
    let m = &release.manifest;
    let blob_ids: BTreeSet<u32> = files
        .iter()
        .flat_map(|&i| m.entries[i].segments.iter().map(|s| s.blob_index))
        .collect();
    let blobs: Vec<_> = blob_ids.iter().map(|&i| m.blobs[i as usize].clone()).collect();
    for &i in files {
        let path = local_path(staging, &m.entries[i].path);
        remove_file(&path)?;
        fs::File::create(&path)?.set_len(m.entries[i].size)?;
    }
    let log = |line: &str| layout.log(line);
    download_blobs_tiered(
        transport,
        &release.tiers(),
        &layout.blob_cache(),
        &blobs,
        &opts.download,
        progress,
        &log,
    )?;
    write_from_blobs(staging, m, files, &Default::default(), &layout.blob_cache(), opts.threads)?;
    let still = verify_tree(staging, m, true, opts.threads, None);
    match still.first() {
        Some(b) => Err(fail(Kind::Integrity, format!("{}: {}", b.path, b.reason))),
        None => Ok(()),
    }
}

/// About the room for the pictures made after the download (`xbp`): 1.77
/// times their WebP files in 3.0.6, and a reserve. Measured on NTFS: a first
/// install of 3.0.6 uses 16.8 GB at most and is asked for 17.9 GB.
fn picture_bytes(m: &Manifest) -> u64 {
    let recipe = format!("{CONTENT_SUBDIR}/{}", crate::xbp::RECIPE_ENTRY);
    if !m.entries.iter().any(|entry| entry.path == recipe) {
        return 0;
    }
    let webp = |path: &str| path.contains("/assets/hd/") && path.ends_with(".webp");
    m.entries.iter().filter(|entry| webp(&entry.path)).map(|entry| entry.size).sum::<u64>() * 21 / 10
}

/// Free space >= pictures to make + blobs still to download + bytes of files to write + 10%.
fn check_space(
    layout: &Layout,
    m: &Manifest,
    fetch: &BTreeSet<usize>,
    blobs: &[xlqy_dist_core::model::BlobRef],
) -> Result<()> {
    let download: u64 = blobs
        .iter()
        .filter(|b| !cache_hit_quick(layout, b))
        .map(|b| b.stored_length)
        .sum();
    let write: u64 = fetch
        .iter()
        .filter(|&&i| m.entries[i].kind == EntryKind::File)
        .map(|&i| m.entries[i].size)
        .sum();
    let need = (download + write) + (download + write) / 10 + picture_bytes(m);
    match free_space(&layout.root) {
        Some(free) if free < need => Err(fail(
            Kind::DiskFull,
            format!("需要 {} GB，{} 只剩 {} GB", gb(need), layout.root.display(), gb(free)),
        )),
        _ => Ok(()),
    }
}

/// Size-only cache probe (the downloader re-hashes before trusting it).
fn cache_hit_quick(layout: &Layout, b: &xlqy_dist_core::model::BlobRef) -> bool {
    fs::metadata(crate::download::cached_path(&layout.blob_cache(), &b.sha256))
        .is_ok_and(|m| m.len() == b.stored_length)
}
