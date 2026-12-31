use bevy::platform::collections::HashMap;
use std::hash::Hash;

/// One value per key, reused while its `source` (the GPU view and sampler it
/// was built from) is unchanged; keys missing from a frame are dropped.
pub(super) struct ReuseCache<K, S, V> {
    entries: HashMap<K, (S, V)>,
}

impl<K, S, V> Default for ReuseCache<K, S, V> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash + Copy, S: PartialEq, V: Clone> ReuseCache<K, S, V> {
    /// This frame's value for every `(key, source)`, building only new or
    /// changed ones.
    pub(super) fn refresh(
        &mut self,
        current: impl IntoIterator<Item = (K, S)>,
        mut build: impl FnMut(&K) -> V,
    ) -> Vec<(K, V)> {
        let mut out = Vec::new();
        let mut kept = HashMap::with_capacity(self.entries.len());
        for (key, source) in current {
            let value = match self.entries.remove(&key) {
                Some((old_source, value)) if old_source == source => value,
                _ => build(&key),
            };
            out.push((key, value.clone()));
            kept.insert(key, (source, value));
        }
        self.entries = kept;
        out
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }
}
