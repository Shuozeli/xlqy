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
use crate::running::{ensure_no_game_running, running_versions, LauncherLock};
use crate::packs::{self, Look};
use crate::{xbp, xsb};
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
            ensure_pictures(layout, &dir, opts, progress)?;
            // A running window goes on reading its packs.
            if running_versions(layout).is_empty() {
                packs::check(layout, &dir, Look::Repair, opts.threads, progress);
            }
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
    ensure_pictures(layout, &dir, opts, progress)?;
    // These hold copies of the files that were just replaced; without their
    // list they are made again.
    let _ = remove_file(&xsb::index_path(&dir));
    packs::check(layout, &dir, Look::Repair, opts.threads, progress);
    progress.set_phase(Phase::Done);
    layout.log(&format!("repaired {} entries of {}", report.repaired, cur.build_seq));
    Ok(report)
}

/// Make the block pictures again that are missing, damaged or made from a
/// file the repair has just replaced. Every one is read and checked.
fn ensure_pictures(layout: &Layout, dir: &std::path::Path, opts: &InstallOptions, progress: &Progress) -> Result<()> {
    let log = |line: &str| layout.log(line);
    xbp::make_pictures(dir, &[], opts.threads, progress, &log).map(|_| ())
}
