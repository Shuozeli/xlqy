//! Crash recovery, post-commit cleanup and local state helpers (design §4.5).

use std::fs;

use anyhow::{Context, Result};
use xlqy_dist_core::envelope::parse_unverified;
use xlqy_dist_core::manifest_codec::decode_manifest;
use xlqy_dist_core::model::{Manifest, Platform, Product};
use xlqy_dist_core::trust::TrustState;
use xlqy_dist_core::{hex_hash, sha256};

use crate::error::{fail, Kind};
use crate::fsutil::remove_tree;
use crate::journal;
use crate::layout::Layout;
use crate::running::{running_versions, LauncherLock};
use crate::state::{self, InstallState, Installed};

#[derive(Debug, PartialEq, Eq)]
pub enum Recovered {
    Clean,
    /// The state commit had happened; only the journal/cleanup was missing.
    FinishedCommitted(u64),
    /// The transaction never committed; its staging/version dirs were removed.
    RolledBack(u64),
}

/// Recover under the launcher lock (taken here).
pub fn recover(layout: &Layout) -> Result<Recovered> {
    let _lock = LauncherLock::acquire(layout)?;
    recover_locked(layout)
}

/// Caller holds [`LauncherLock`]. Idempotent: safe to run at every start.
pub fn recover_locked(layout: &Layout) -> Result<Recovered> {
    let result = match journal::read(&layout.journal())? {
        None => Recovered::Clean,
        Some(j) => {
            let st = state::load(&layout.state_file())?;
            let committed = st.as_ref().and_then(|s| s.current.as_ref()).is_some_and(|c| {
                c.build_seq == j.build_seq && c.manifest_sha256 == j.manifest_sha256
            });
            if committed {
                layout.log(&format!("recover: transaction {} was committed", j.build_seq));
                journal::clear(&layout.journal())?;
                if let Some(st) = &st {
                    cleanup(layout, st)?;
                }
                return Ok(Recovered::FinishedCommitted(j.build_seq));
            }
            // `installed.xst` is the commit point, so leftovers are harmless:
            // a tree that cannot be removed now (a scanner holds a file) is
            // removed by the next install / cleanup instead of blocking it.
            let keep = installed_seqs(st.as_ref());
            if let Err(e) = remove_tree(&layout.staging_dir(j.build_seq)) {
                layout.log(&format!("recover: keep staging {}: {e:#}", j.build_seq));
            }
            if !keep.contains(&j.build_seq) {
                if let Err(e) = remove_tree(&layout.version_dir(j.build_seq)) {
                    layout.log(&format!("recover: keep uncommitted {}: {e:#}", j.build_seq));
                }
            }
            layout.log(&format!("recover: rolled back uncommitted {}", j.build_seq));
            journal::clear(&layout.journal())?;
            Recovered::RolledBack(j.build_seq)
        }
    };
    remove_stale_staging(layout)?;
    Ok(result)
}

fn installed_seqs(st: Option<&InstallState>) -> Vec<u64> {
    st.map(|s| {
        [&s.current, &s.previous]
            .into_iter()
            .flatten()
            .map(|v| v.build_seq)
            .collect()
    })
    .unwrap_or_default()
}

/// Without an open journal no staging tree can be live: remove them, and
/// partial blob downloads. Finished blobs stay for resume.
fn remove_stale_staging(layout: &Layout) -> Result<()> {
    let Ok(entries) = fs::read_dir(layout.staging()) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        if entry.file_name() != "blobs" && entry.path().is_dir() {
            if let Err(e) = remove_tree(&entry.path()) {
                layout.log(&format!("recover: keep stale {}: {e:#}", entry.path().display()));
            }
        }
    }
    if let Ok(entries) = fs::read_dir(layout.blob_cache()) {
        for entry in entries.flatten() {
            if entry.path().extension().is_some_and(|e| e == "part") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    Ok(())
}

/// After a commit: keep `current` + `previous` (and anything in use), drop
/// the blob cache and manifests nothing references.
pub fn cleanup(layout: &Layout, st: &InstallState) -> Result<()> {
    let keep = installed_seqs(Some(st));
    let busy = running_versions(layout);
    if let Ok(entries) = fs::read_dir(layout.versions()) {
        for entry in entries.flatten() {
            let Some(seq) = entry.file_name().to_str().and_then(|n| n.parse::<u64>().ok()) else {
                continue;
            };
            if !keep.contains(&seq) && !busy.contains(&seq) {
                if let Err(e) = remove_tree(&entry.path()) {
                    layout.log(&format!("cleanup: keep {seq}: {e:#}"));
                }
            }
        }
    }
    // Only space is at stake: a cache a scanner still holds is removed by a
    // later cleanup.
    if let Err(e) = remove_tree(&layout.blob_cache()) {
        layout.log(&format!("cleanup: keep blob cache: {e:#}"));
    }
    let wanted: Vec<String> = [&st.current, &st.previous]
        .into_iter()
        .flatten()
        .map(|v| format!("{}.xsg", hex_hash(&v.manifest_sha256)))
        .collect();
    if let Ok(entries) = fs::read_dir(layout.manifests()) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !wanted.contains(&name) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    Ok(())
}

/// The locally stored signed manifest of an installed version. It was
/// verified against the release keys when installed; here its digest must
/// still match the state file.
pub fn load_manifest(layout: &Layout, v: &Installed) -> Result<Manifest> {
    let path = layout.manifest_file(&v.manifest_sha256);
    let bytes = fs::read(&path).map_err(|e| {
        fail(
            Kind::Integrity,
            format!("installed manifest {} unreadable: {e}", path.display()),
        )
    })?;
    if sha256(&bytes) != v.manifest_sha256 {
        return Err(fail(Kind::Integrity, "installed manifest digest mismatch"));
    }
    let payload = parse_unverified(&bytes)?.payload;
    decode_manifest(&payload).context("installed manifest")
}

/// Record accepted key-set / channel `seq` values (rollback protection)
/// without changing the installed version.
pub fn persist_trust(
    layout: &Layout,
    product: Product,
    platform: Platform,
    channel: &str,
    trust: &TrustState,
) -> Result<()> {
    let _lock = LauncherLock::acquire(layout)?;
    let mut st = state::load(&layout.state_file())?
        .unwrap_or_else(|| InstallState::empty(product, platform, channel));
    st.trust = trust.clone();
    st.channel = channel.to_string();
    st.updated_unix = crate::now_unix();
    state::save(&layout.state_file(), &st)
}

/// Trust state to start a check from (empty before the first install).
pub fn load_trust(layout: &Layout) -> Result<TrustState> {
    Ok(state::load(&layout.state_file())?
        .map(|s| s.trust)
        .unwrap_or_default())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn cleanup_after_a_commit_succeeds_when_the_blob_cache_cannot_be_removed() {
        // Arrange: the blob cache sits in a directory nothing may delete
        // from (as a scanner holding a cached blob does on Windows).
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path().join("game"));
        fs::create_dir_all(layout.blob_cache()).unwrap();
        fs::write(layout.blob_cache().join("x.xblob"), b"x").unwrap();
        fs::set_permissions(layout.staging(), fs::Permissions::from_mode(0o555)).unwrap();
        let st = InstallState::empty(Product::Game, crate::current_platform(), "stable");

        // Act
        let result = cleanup(&layout, &st);

        // Assert
        fs::set_permissions(layout.staging(), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn rollback_of_an_open_transaction_succeeds_when_staging_cannot_be_removed() {
        // Arrange: an uncommitted journal whose staging tree is stuck.
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path().join("game"));
        let staging = layout.staging_dir(7);
        fs::create_dir_all(staging.join("sub")).unwrap();
        fs::write(staging.join("sub/f"), b"x").unwrap();
        journal::begin(&layout.journal(), &journal::Journal { build_seq: 7, manifest_sha256: [0; 32] }).unwrap();
        fs::set_permissions(layout.staging(), fs::Permissions::from_mode(0o555)).unwrap();

        // Act
        let result = recover_locked(&layout);

        // Assert
        fs::set_permissions(layout.staging(), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(result.unwrap(), Recovered::RolledBack(7));
        assert!(journal::read(&layout.journal()).unwrap().is_none());
    }
}
