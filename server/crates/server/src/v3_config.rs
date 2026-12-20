//! Server-side atomic dynamic configuration store for XLQY 3.0 (`data/v3/*.json`).
//!
//! All 3.0 gameplay rules (economy, map policies, dynamic rates, equipment
//! affixes/recycle/upgrades/enchants, world bosses, pets/gacha, dungeons/dailies)
//! are loaded from disk and can be hot-reloaded at runtime without restarting
//! the server. If a modified JSON file fails parsing or validation, the
//! previously active valid configuration remains in effect.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::SystemTime;

use xlqy3_shared::v3::config::V3ConfigBundle;

const CONFIG_FILES: [&str; 9] = [
    "economy.json",
    "economy_cycle.json",
    "map_policy.json",
    "dynamic_rates.json",
    "equipment_rules.json",
    "world_bosses.json",
    "pets_gacha.json",
    "dungeons_dailies.json",
    "titles.json",
];

#[derive(Debug)]
struct StoreInner {
    dir: PathBuf,
    bundle: Arc<V3ConfigBundle>,
    fingerprint: Vec<(String, Option<SystemTime>)>,
    generation: u64,
}

/// Thread-safe, atomically hot-reloadable configuration store.
#[derive(Debug)]
pub struct V3ConfigStore {
    inner: RwLock<StoreInner>,
}

impl V3ConfigStore {
    pub fn load(dir: impl Into<PathBuf>) -> Result<Self, String> {
        let dir = dir.into();
        let bundle = Arc::new(V3ConfigBundle::load_from_dir(&dir)?);
        let fingerprint = read_fingerprint(&dir);
        Ok(Self {
            inner: RwLock::new(StoreInner {
                dir,
                bundle,
                fingerprint,
                generation: 1,
            }),
        })
    }

    /// Snapshot the currently active configuration bundle (`O(1)` Arc clone).
    pub fn current(&self) -> Arc<V3ConfigBundle> {
        self.inner
            .read()
            .expect("v3 config lock poisoned")
            .bundle
            .clone()
    }

    /// Monotonically increasing reload generation counter.
    pub fn generation(&self) -> u64 {
        self.inner
            .read()
            .expect("v3 config lock poisoned")
            .generation
    }

    /// Re-read and validate all 8 JSON files, atomically swapping on success.
    /// On error, the previous valid config stays active.
    pub fn force_reload(&self) -> Result<u64, String> {
        let dir = self
            .inner
            .read()
            .expect("v3 config lock poisoned")
            .dir
            .clone();
        let next_bundle = Arc::new(V3ConfigBundle::load_from_dir(&dir)?);
        let next_fp = read_fingerprint(&dir);
        let mut guard = self.inner.write().expect("v3 config lock poisoned");
        guard.bundle = next_bundle;
        guard.fingerprint = next_fp;
        guard.generation += 1;
        Ok(guard.generation)
    }

    /// Check file mtimes; only reload if at least one `data/v3/*.json` changed.
    /// Returns `Ok(Some(new_gen))` if reloaded, `Ok(None)` if unchanged.
    pub fn reload_if_changed(&self) -> Result<Option<u64>, String> {
        let (dir, old_fp) = {
            let guard = self.inner.read().expect("v3 config lock poisoned");
            (guard.dir.clone(), guard.fingerprint.clone())
        };
        let now_fp = read_fingerprint(&dir);
        if now_fp == old_fp {
            return Ok(None);
        }
        self.force_reload().map(Some)
    }
}

fn read_fingerprint(dir: &Path) -> Vec<(String, Option<SystemTime>)> {
    CONFIG_FILES
        .iter()
        .map(|name| {
            let mtime = std::fs::metadata(dir.join(name))
                .and_then(|m| m.modified())
                .ok();
            ((*name).to_string(), mtime)
        })
        .collect()
}

static GLOBAL_V3_CONFIG: OnceLock<V3ConfigStore> = OnceLock::new();

/// Initialize the process-wide `V3ConfigStore` (e.g. from `data/v3`).
pub fn init_global(dir: impl Into<PathBuf>) -> Result<&'static V3ConfigStore, String> {
    let store = V3ConfigStore::load(dir)?;
    let _ = GLOBAL_V3_CONFIG.set(store);
    Ok(global())
}

/// Access the process-wide `V3ConfigStore`, auto-discovering `data/v3` if
/// `init_global` was not called explicitly (convenient for unit tests).
pub fn global() -> &'static V3ConfigStore {
    GLOBAL_V3_CONFIG.get_or_init(|| {
        let candidates = [
            PathBuf::from("data/v3"),
            PathBuf::from("../data/v3"),
            PathBuf::from("../../data/v3"),
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3"),
        ];
        for cand in candidates {
            if cand.join("economy.json").exists() {
                if let Ok(store) = V3ConfigStore::load(&cand) {
                    return store;
                }
            }
        }
        panic!("could not locate data/v3/*.json for V3ConfigStore");
    })
}

/// Convenience helper: snapshot the active `V3ConfigBundle`.
pub fn current() -> Arc<V3ConfigBundle> {
    global().current()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDirGuard(PathBuf);
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn copy_repo_v3_to_temp() -> TempDirGuard {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3");
        let dir = std::env::temp_dir().join(format!("xlqy-v3-cfg-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        for file in CONFIG_FILES {
            std::fs::copy(src.join(file), dir.join(file)).expect("copy v3 json");
        }
        TempDirGuard(dir)
    }

    #[test]
    fn hot_reload_swaps_config_atomically_and_rejects_invalid_edits() {
        let tmp = copy_repo_v3_to_temp();
        let store = V3ConfigStore::load(&tmp.0).expect("initial load");
        assert_eq!(store.generation(), 1);
        assert_eq!(store.current().economy.starter_pack.money, 100_000);

        // Mutate starter_pack.money dynamically on disk and force reload.
        let econ_path = tmp.0.join("economy.json");
        let updated = std::fs::read_to_string(&econ_path)
            .unwrap()
            .replace("\"money\": 100000", "\"money\": 250000");
        std::fs::write(&econ_path, updated).unwrap();
        let gen = store.force_reload().expect("hot reload valid edit");
        assert_eq!(gen, 2);
        assert_eq!(store.current().economy.starter_pack.money, 250_000);

        // Write broken JSON: reload must fail and keep generation 2 intact!
        std::fs::write(&econ_path, "{ broken json ").unwrap();
        assert!(store.force_reload().is_err());
        assert_eq!(store.generation(), 2);
        assert_eq!(store.current().economy.starter_pack.money, 250_000);
    }
}
