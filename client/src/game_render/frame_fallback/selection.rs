use bevy::platform::collections::HashMap;

pub(crate) struct FrameFallback<T> {
    displayed: HashMap<String, (String, T)>,
}

impl<T> Default for FrameFallback<T> {
    fn default() -> Self {
        Self {
            displayed: HashMap::new(),
        }
    }
}

impl<T: Clone> FrameFallback<T> {
    /// Visuals with a remembered frame (resource probe).
    pub(crate) fn len(&self) -> usize {
        self.displayed.len()
    }

    pub(crate) fn select(&mut self, visual: &str, identity: &str, requested: T, loaded: bool) -> T {
        if loaded {
            self.displayed
                .insert(visual.into(), (identity.into(), requested.clone()));
            return requested;
        }
        self.displayed
            .get(visual)
            .filter(|(displayed_identity, _)| displayed_identity == identity)
            .map(|(_, value)| value.clone())
            .unwrap_or(requested)
    }

    pub(crate) fn remove(&mut self, visual: &str) {
        self.displayed.remove(visual);
    }
}
