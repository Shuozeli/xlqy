//! On-disk layout of a game root (design §4.5):
//!
//! ```text
//! <root>/versions/<build_seq>/     installed, read-only trees
//! <root>/staging/<build_seq>/      tree being built
//! <root>/staging/blobs/            download cache (<sha>.xblob, <sha>.part)
//! <root>/state/installed.xst       commit point (FlatBuffers InstallState)
//! <root>/state/install.journal     open transaction, for crash recovery
//! <root>/state/manifests/<sha>.xsg signed manifests of installed versions
//! <root>/state/mirrors.txt         base_urls of the last verified pointer
//! <root>/state/launcher.lock       one launcher per root
//! <root>/state/running             pid of the game we launched
//! <root>/logs/launcher.log
//! ```

use std::path::{Path, PathBuf};

use xlqy_dist_core::{hex_hash, Hash};

#[derive(Clone, Debug)]
pub struct Layout {
    pub root: PathBuf,
}

impl Layout {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }
    pub fn version_dir(&self, build_seq: u64) -> PathBuf {
        self.versions().join(build_seq.to_string())
    }
    pub fn staging(&self) -> PathBuf {
        self.root.join("staging")
    }
    pub fn staging_dir(&self, build_seq: u64) -> PathBuf {
        self.staging().join(build_seq.to_string())
    }
    pub fn repair_dir(&self, build_seq: u64) -> PathBuf {
        self.staging().join(format!("repair-{build_seq}"))
    }
    pub fn blob_cache(&self) -> PathBuf {
        self.staging().join("blobs")
    }
    pub fn state_dir(&self) -> PathBuf {
        self.root.join("state")
    }
    pub fn state_file(&self) -> PathBuf {
        self.state_dir().join("installed.xst")
    }
    pub fn journal(&self) -> PathBuf {
        self.state_dir().join("install.journal")
    }
    pub fn manifests(&self) -> PathBuf {
        self.state_dir().join("manifests")
    }
    pub fn manifest_file(&self, sha: &Hash) -> PathBuf {
        self.manifests().join(format!("{}.xsg", hex_hash(sha)))
    }
    /// Signed mirror list of the last verified channel pointer
    /// ([`crate::ops::remembered_mirrors`]).
    pub fn mirrors_file(&self) -> PathBuf {
        self.state_dir().join("mirrors.txt")
    }
    pub fn lock_file(&self) -> PathBuf {
        self.state_dir().join("launcher.lock")
    }
    pub fn running_file(&self) -> PathBuf {
        self.state_dir().join("running")
    }
    pub fn log_file(&self) -> PathBuf {
        self.root.join("logs").join("launcher.log")
    }

    /// Append one line to this root's log and to the user's launcher log
    /// ([`crate::logfile`]); best effort.
    pub fn log(&self, line: &str) {
        crate::logfile::write(&format!("[{}] {line}", self.root.display()));
        use std::io::Write;
        let path = self.log_file();
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")));
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{} {line}", crate::now_unix());
        }
    }
}
