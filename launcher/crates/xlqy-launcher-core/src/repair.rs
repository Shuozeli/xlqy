//! "验证并修复" (design §4.3, §4.7): full SHA-256 of the current version;
//! broken entries are rebuilt from blobs in `staging/repair-<n>` and moved
//! into place one file at a time (each file is either old or new, so an
//! interrupted repair is simply re-run). Refused while the game runs.

use std::collections::BTreeSet;
use std::fs;

use anyhow::Result;
use xlqy_dist_core::model::{EntryKind, Manifest};

use crate::download::download_blobs_tiered;
use crate::mirrors::Tiers;
use crate::error::{fail, Kind};
use crate::fsutil::{remove_file, remove_tree, set_installed_mode};
use crate::install::InstallOptions;
use crate::layout::Layout;
use crate::materialize::{local_path, make_symlink, write_from_blobs};
use crate::progress::{Phase, Progress};
use crate::recovery::{load_manifest, recover_locked};
use crate::running::{ensure_no_game_running, LauncherLock};
use crate::{xsb, xsf};
use crate::state::{self, Installed};
use crate::transport::Transport;
use crate::verify::{verify_tree, Mismatch};

#[derive(Clone, Debug, Default)]
pub struct RepairReport {
    pub build_seq: u64,
    pub entries: usize,
    pub bad: Vec<Mismatch>,
    pub repaired: usize,
    pub blobs_fetched: usize,
}

/// The current version and its manifest, or `NotInstalled`.
pub fn current(layout: &Layout) -> Result<(Installed, Manifest)> {
    let st = state::load(&layout.state_file())?;
    let cur = st
        .and_then(|s| s.current)
        .ok_or_else(|| fail(Kind::NotInstalled, "no installed version"))?;
    let m = load_manifest(layout, &cur)?;
    Ok((cur, m))
}

/// Verify (and with `transport` + `mirrors`, repair) the current version.
pub fn verify_and_repair(
    layout: &Layout,
    repair: Option<(&dyn Transport, &Tiers)>,
    opts: &InstallOptions,
    progress: &Progress,
) -> Result<RepairReport> {
    let _lock = LauncherLock::acquire(layout)?;
    recover_locked(layout)?;
    let (cur, m) = current(layout)?;
    let dir = layout.version_dir(cur.build_seq);
    progress.set_phase(Phase::Verifying);
    progress.reset(m.install_size, 0);
    let bad = verify_tree(&dir, &m, true, opts.threads, Some(progress));
    let mut report = RepairReport {
        build_seq: cur.build_seq,
        entries: m.entries.len(),
        bad: bad.clone(),
        ..Default::default()
    };
    let Some((transport, mirrors)) = repair.filter(|_| !bad.is_empty()) else {
        if repair.is_some() {
            ensure_xsf(layout, &dir, opts, progress)?;
            ensure_xsb(layout, &dir, false, progress);
        }
        progress.set_phase(Phase::Done);
        return Ok(report);
    };
    // Any game window may read this version's files (多开).
    ensure_no_game_running(layout, "repair")?;
    let files: BTreeSet<usize> = bad
        .iter()
        .map(|b| b.index)
        .filter(|&i| m.entries[i].kind == EntryKind::File)
        .collect();
    let work = layout.repair_dir(cur.build_seq);
    remove_tree(&work)?;
    for &i in &files {
        let path = local_path(&work, &m.entries[i].path);
        fs::create_dir_all(path.parent().expect("parent"))?;
        fs::File::create(&path)?.set_len(m.entries[i].size)?;
    }
    let blob_ids: BTreeSet<u32> = files
        .iter()
        .flat_map(|&i| m.entries[i].segments.iter().map(|s| s.blob_index))
        .collect();
    let blobs: Vec<_> = blob_ids.iter().map(|&i| m.blobs[i as usize].clone()).collect();
    progress.set_phase(Phase::Downloading);
    let log = |line: &str| layout.log(line);
    let stats = download_blobs_tiered(
        transport,
        mirrors,
        &layout.blob_cache(),
        &blobs,
        &opts.download,
        progress,
        &log,
    )?;
    report.blobs_fetched = stats.fetched.len();
    progress.set_phase(Phase::Writing);
    write_from_blobs(&work, &m, &files, &Default::default(), &layout.blob_cache(), opts.threads)?;
    let check = verify_tree(&work, &m, true, opts.threads, None);
    if let Some(b) = check.iter().find(|b| files.contains(&b.index)) {
        return Err(fail(Kind::Integrity, format!("{}: {} after repair", b.path, b.reason)));
    }
    // Directories first (sorted entries put parents before children).
    for b in &bad {
        let e = &m.entries[b.index];
        let target = local_path(&dir, &e.path);
        match e.kind {
            EntryKind::Dir => {
                if fs::symlink_metadata(&target).is_ok_and(|md| !md.is_dir()) {
                    remove_file(&target)?;
                }
                fs::create_dir_all(&target)?;
            }
            EntryKind::Symlink => {
                if fs::symlink_metadata(&target).is_ok() {
                    remove_file(&target).or_else(|_| remove_tree(&target))?;
                }
                make_symlink(e.link_target.as_deref().unwrap_or_default(), &target)?;
            }
            EntryKind::File => {
                let fresh = local_path(&work, &e.path);
                set_installed_mode(&fresh, e.mode)?;
                fs::create_dir_all(target.parent().expect("parent"))?;
                if fs::symlink_metadata(&target).is_ok_and(|md| md.is_dir()) {
                    remove_tree(&target)?;
                }
                #[cfg(windows)]
                remove_file(&target)?;
                fs::rename(&fresh, &target)?;
            }
        }
        report.repaired += 1;
    }
    remove_tree(&work)?;
    remove_tree(&layout.blob_cache())?;
    let after = verify_tree(&dir, &m, false, opts.threads, None);
    if let Some(b) = after.first() {
        return Err(fail(Kind::Integrity, format!("{}: {} after repair", b.path, b.reason)));
    }
    ensure_xsf(layout, &dir, opts, progress)?;
    ensure_xsb(layout, &dir, true, progress);
    progress.set_phase(Phase::Done);
    layout.log(&format!("repaired {} entries of {}", report.repaired, cur.build_seq));
    Ok(report)
}

/// A repair restores the install-time small-file packs (`xsb/mod.rs`) when
/// their list is missing (a version installed by an older launcher), and
/// rebuilds them (`rebuild`) after replacing files, since a pack holds
/// copies of files the repair may just have replaced. A running game that
/// loses a pack meanwhile reads the loose files.
fn ensure_xsb(layout: &Layout, dir: &std::path::Path, rebuild: bool, progress: &Progress) {
    let log = |line: &str| layout.log(line);
    if !rebuild && xsb::index_path(dir).is_file() {
        return;
    }
    // The repair itself is complete: a cancel here only stops the packing.
    if let Err(e) = xsb::pack_version(dir, progress, &log) {
        layout.log(&format!("xsb after repair: {e:#}"));
    }
}

/// A repair also restores the install-time XSF sprite conversion and the
/// map image packs (`xsf/mod.rs`, `xsf/maps.rs`) when a list is missing: a version installed by an older
/// launcher, or an `xsf` tree someone deleted. It also removes the #129
/// per-frame PNG split such a version may still have. Files written next to
/// a running game are harmless: a window reads XSF files only if the list
/// existed when it started, and falls back to the PNG sheet on any miss.
fn ensure_xsf(layout: &Layout, dir: &std::path::Path, opts: &InstallOptions, progress: &Progress) -> Result<()> {
    let log = |line: &str| layout.log(line);
    if !xsf::missing_steps(dir) {
        xsf::remove_legacy_split(dir, &log);
        return Ok(());
    }
    // The repair itself is complete: a cancel here only stops the conversion.
    if let Err(e) = xsf::optimize_missing(dir, opts.threads, progress, &log) {
        layout.log(&format!("xsf after repair: {e:#}"));
    }
    Ok(())
}
