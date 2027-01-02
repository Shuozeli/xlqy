//! Logic updates (docs/mobile-redesign.md §13). The game logic (this Rust
//! library and the GDScript pack) is installed from the signed `android` dist
//! channel into `files/logic` by the desktop launcher's installer
//! (`xlqy_launcher_core::ops`). Assets never change and stay in the APK.
//! `scripts/Boot.gd` loads the version named by the boot record on the next
//! start and falls back when a version fails to boot.

mod boot_record;
pub mod bridge;
mod config;
mod failure;
mod runtime;
mod worker;

pub use boot_record::{BootRecord, MAX_ATTEMPTS};
pub use config::{ApkInfo, CHANNEL};
pub use runtime::{mark_boot_ok, retry, running_seq, start, view};
pub use worker::{Phase, UpdateView};

#[cfg(test)]
mod fallback_tests;
#[cfg(test)]
mod tests;
