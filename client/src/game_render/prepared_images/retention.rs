use bevy::platform::collections::{HashMap, HashSet};

/// Active specialized clip plus body stand/run/death, mounted stand/run, the
/// eight single-frame meditation directions, one spell bridge per direction,
/// and one body and mounted stand/run bridge per direction, plus the nine
/// source ActionMenu poses in the current facing. Cold clips still
/// load on demand; the bridges prevent an authoritative form, action, and
/// direction change in one snapshot from exposing a stale or empty sprite.
pub(crate) const MAX_LOCAL_IMAGES: usize = 9 * 16;

// Keep the generic default large enough for the independent remote-image pool.
// The local player field selects MAX_LOCAL_IMAGES explicitly below its owner;
// changing this default would silently shrink other PreparedImages users.
const DEFAULT_IMAGE_LIMIT: usize = 10 * 8 * 16 + 8;

#[derive(Default)]
pub(crate) struct PreparedImages<T, const LIMIT: usize = DEFAULT_IMAGE_LIMIT> {
    images: HashMap<String, T>,
    // Retain pending requests even if the desired plan changes, so changing
    // direction/equipment cannot evade the in-flight limit every render frame.
    pending: HashMap<String, T>,
    // The last `replace_with` admitted every URL it was given: replaying the
    // same URL set (in any order) would change nothing but `pending`.
    complete: bool,
}

impl<T: Clone, const LIMIT: usize> PreparedImages<T, LIMIT> {
    /// Retained plus in-flight images (resource probe).
    pub(crate) fn len(&self) -> usize {
        self.images.len() + self.pending.len()
    }

    /// The URLs still loading as of the last `replace_with` or `settle`.
    pub(crate) fn pending_urls(&self) -> impl Iterator<Item = &str> {
        self.pending.keys().map(String::as_str)
    }

    /// Whether the last plan was admitted in full (see `complete`).
    pub(crate) fn complete(&self) -> bool {
        self.complete
    }

    /// The `pending` bookkeeping of `replace_with` without a new plan.
    pub(crate) fn settle(&mut self, mut is_pending: impl FnMut(&T) -> bool) {
        self.pending.retain(|_, image| is_pending(image));
    }

    pub(crate) fn get(&self, url: &str) -> Option<&T> {
        self.images.get(url)
    }

    pub(crate) fn has_all(&self, urls: &[String]) -> bool {
        self.pending.is_empty() && urls.iter().all(|url| self.images.contains_key(url))
    }

    pub(crate) fn replace_with(
        &mut self,
        urls: impl IntoIterator<Item = String>,
        max_pending: usize,
        mut is_pending: impl FnMut(&T) -> bool,
        mut load: impl FnMut(&str) -> T,
    ) -> bool {
        self.pending.retain(|_, image| is_pending(image));
        let mut desired = HashSet::new();
        let mut ordered = Vec::new();
        for url in urls {
            if desired.insert(url.clone()) {
                ordered.push(url);
            }
            if desired.len() > LIMIT {
                self.images.clear();
                self.complete = false;
                return false;
            }
        }
        self.images.retain(|url, _| desired.contains(url));
        for url in ordered {
            if self.images.contains_key(&url) {
                continue;
            }
            if let Some(image) = self.pending.get(&url) {
                self.images.insert(url, image.clone());
            } else if self.pending.len() < max_pending {
                let image = load(&url);
                self.pending.insert(url.clone(), image.clone());
                self.images.insert(url, image);
            }
        }
        self.complete = self.images.len() == desired.len();
        true
    }
}
