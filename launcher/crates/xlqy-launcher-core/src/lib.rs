//! XLQY launcher core (design `docs/installer-launcher-design.md` §4–§5, §7).
//!
//! Everything the launcher does without a window: fetch and verify the
//! signed channel pointer / key set / manifest ([`remote`]), download blobs
//! concurrently with retry, mirror fallback and blob-granular resume
//! ([`download`]), build a new version in a staging directory reusing
//! unchanged files ([`materialize`]), commit it atomically with a journal and
//! crash recovery ([`install`]), verify and repair ([`repair`]), detect a
//! running game ([`running`]) and launch it offline ([`launch`]).
//!
//! The Tauri app (`xlqy-launcher`) and the headless `xlqy-launcher-cli` are
//! thin front-ends over these modules. All content-model logic (FlatBuffers,
//! signatures, rollback rules, blob decoding) comes from `xlqy-dist-core`.

pub mod choice;
pub mod cli;
pub mod cli_setup;
pub mod diagnostics;
pub mod download;
pub mod error;
pub mod fault;
pub mod filepacks;
pub mod fsutil;
pub mod i18n;
pub mod install;
pub mod journal;
pub mod launch;
pub mod layout;
pub mod location;
mod look;
pub mod logfile;
pub mod materialize;
pub mod mirrors;
pub mod offline;
pub mod ops;
pub mod packs;
pub mod paths;
pub mod progress;
pub mod recovery;
pub mod region;
pub mod relocate;
pub mod remote;
pub mod repair;
pub mod roots;
pub mod running;
pub mod selfupdate;
pub mod settings;
pub mod setup;
pub mod shell;
mod sizes;
pub mod xbp;
pub mod xsb;
pub mod xsf;
pub mod state;
pub mod transport;
pub mod verify;
pub mod webview2;

pub use xlqy_dist_core as dist;

/// Platform this launcher build installs for.
pub fn current_platform() -> dist::model::Platform {
    if cfg!(windows) {
        dist::model::Platform::WindowsX64
    } else {
        dist::model::Platform::MacosArm64
    }
}

/// Seconds since the Unix epoch (0 if the clock is before 1970).
pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
