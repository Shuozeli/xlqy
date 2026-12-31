//! What changed since the last snapshot.

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use serde_json::{json, Map, Value};

pub(super) fn hash_of<F: FnOnce(&mut DefaultHasher)>(f: F) -> u64 {
    let mut h = DefaultHasher::new();
    // Non-zero sentinel seed so initial 0 fingerprint never collides with a real hash.
    0x9e37_79b9_7f4a_7c15u64.hash(&mut h);
    f(&mut h);
    let v = h.finish();
    if v == 0 {
        1
    } else {
        v
    }
}

/// Large sections only a window reads, 7-30 KB each. The delta just names one
/// in `lazy` when it changes, and it is not even built until a window asks for
/// it (`section_json`). Built and sent with every change, they stopped the main
/// thread for 10-20 ms with no window open.
pub const LAZY_SECTIONS: [&str; 10] = [
    "character",
    "equip",
    "bag",
    "skills",
    "tasks",
    "craft",
    "assistant",
    "activity",
    "ranking",
    "playerLog",
];

/// Which of [`LAZY_SECTIONS`] this update builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LazyBuild<'a> {
    None,
    Only(&'a str),
    /// Tests read the whole snapshot.
    All,
}

pub(super) struct Delta<'a> {
    pub(super) changed: Map<String, Value>,
    pub(super) build: LazyBuild<'a>,
}

impl Delta<'_> {
    pub(super) fn insert(&mut self, key: String, value: Value) {
        self.changed.insert(key, value);
    }

    pub(super) fn name_lazy(&mut self, key: &str) {
        let names = self.changed.entry("lazy").or_insert_with(|| json!([]));
        if let Value::Array(names) = names {
            names.push(json!(key));
        }
    }
}

pub(super) fn put_if_changed<F: FnOnce() -> Value>(
    full: &mut Map<String, Value>,
    delta: &mut Delta,
    slot_fp: &mut u64,
    next_fp: u64,
    key: &str,
    build: F,
) {
    let changed = *slot_fp != next_fp;
    *slot_fp = next_fp;
    if LAZY_SECTIONS.contains(&key) {
        if changed {
            full.remove(key);
            delta.name_lazy(key);
        }
        let wanted = match delta.build {
            LazyBuild::None => false,
            LazyBuild::Only(name) => name == key,
            LazyBuild::All => true,
        };
        if wanted && !full.contains_key(key) {
            full.insert(key.to_owned(), build());
        }
        return;
    }
    if !changed && full.contains_key(key) {
        return;
    }
    let value = build();
    // A fingerprint covers more than the section shows.
    if full.get(key) != Some(&value) {
        full.insert(key.to_owned(), value.clone());
        delta.insert(key.to_owned(), value);
    }
}
