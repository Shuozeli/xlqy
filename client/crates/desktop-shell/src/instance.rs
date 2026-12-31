//! Several game windows at once (desktop/electron/instance.js).
//!
//! Each process takes the lowest free slot by locking
//! `<base>/instances/slot-<N>.lock`. Slot 0 keeps `<base>` as its data
//! directory, slot N uses `<base>/instances/<N>`. Offline play has one save,
//! so it also takes `<base>/instances/offline.lock`.

use std::path::{Path, PathBuf};

use crate::lock::{try_lock, FileLock};
use crate::ShellError;

pub const MAX_INSTANCES: usize = 8;
const ALL_BUSY: &str = "最多同时运行 8 个游戏窗口";
const OFFLINE_BUSY: &str = "离线模式只能运行一个游戏窗口";

#[derive(Debug)]
pub struct Instance {
    pub slot: usize,
    pub user_data: PathBuf,
    pub log_name: String,
    _locks: Vec<FileLock>,
}

/// Claim a slot under `base`. `offline` also claims the one offline game,
/// unless `own_save` (an automated run with its own save directory).
pub fn claim_instance(base: &Path, offline: bool, own_save: bool) -> Result<Instance, ShellError> {
    let directory = base.join("instances");
    let mut locks = Vec::new();
    if offline && !own_save {
        let lock = try_lock(&directory.join("offline.lock"));
        locks.push(lock.ok_or_else(|| ShellError(OFFLINE_BUSY.into()))?);
    }
    for slot in 0..MAX_INSTANCES {
        let Some(lock) = try_lock(&directory.join(format!("slot-{slot}.lock"))) else {
            continue;
        };
        locks.push(lock);
        return Ok(Instance {
            slot,
            user_data: if slot == 0 {
                base.to_path_buf()
            } else {
                directory.join(slot.to_string())
            },
            log_name: if slot == 0 {
                "xlqy.log".to_owned()
            } else {
                format!("xlqy-{}.log", slot + 1)
            },
            _locks: locks,
        });
    }
    Err(ShellError(ALL_BUSY.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::TemporaryDirectory;

    #[test]
    fn the_second_window_gets_its_own_slot_data_and_log() {
        // Arrange
        let base = TemporaryDirectory::new("instance-slots");
        let first = claim_instance(base.path(), false, false).unwrap();

        // Act
        let second = claim_instance(base.path(), false, false).unwrap();

        // Assert
        assert_eq!((first.slot, first.user_data.as_path()), (0, base.path()));
        assert_eq!(second.slot, 1);
        assert_eq!(second.user_data, base.path().join("instances/1"));
        assert_eq!(second.log_name, "xlqy-2.log");
    }

    #[test]
    fn a_closed_window_frees_its_slot() {
        // Arrange
        let base = TemporaryDirectory::new("instance-free");
        drop(claim_instance(base.path(), false, false).unwrap());

        // Act
        let next = claim_instance(base.path(), false, false).unwrap();

        // Assert
        assert_eq!(next.slot, 0);
    }

    #[test]
    fn a_ninth_window_is_refused() {
        // Arrange
        let base = TemporaryDirectory::new("instance-full");
        let _held: Vec<_> = (0..MAX_INSTANCES)
            .map(|_| claim_instance(base.path(), false, false).unwrap())
            .collect();

        // Act
        let refused = claim_instance(base.path(), false, false);

        // Assert
        assert_eq!(refused.unwrap_err().0, ALL_BUSY);
    }

    #[test]
    fn offline_play_runs_once_unless_it_has_its_own_save() {
        // Arrange
        let base = TemporaryDirectory::new("instance-offline");
        let _playing = claim_instance(base.path(), true, false).unwrap();

        // Act
        let second = claim_instance(base.path(), true, false);
        let online = claim_instance(base.path(), false, false);
        let automated = claim_instance(base.path(), true, true);

        // Assert
        assert_eq!(second.unwrap_err().0, OFFLINE_BUSY);
        assert!(online.is_ok() && automated.is_ok());
    }
}
