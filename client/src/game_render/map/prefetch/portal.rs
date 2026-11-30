//! Warm the destination of a portal the character is walking towards.
//!
//! Within `RADIUS` of a map exit marker the destination map's typed frame
//! and minimap are fetched in the background (the asset stream keeps them),
//! so crossing the portal does not start with a cold map request. Bounded:
//! at most `MAX_PER_VISIT` destinations per stay on a map, each once.

use std::collections::BTreeSet;
use std::sync::Mutex;

use bevy::prelude::Vec2;

/// World pixels; about two screens.
pub(crate) const RADIUS: f32 = 1_200.0;
pub(crate) const MAX_PER_VISIT: usize = 3;

#[derive(Default)]
pub(crate) struct Visit {
    map: String,
    warmed: BTreeSet<String>,
}

impl Visit {
    /// Destinations to warm now for a character at `at` on `map`.
    pub(crate) fn due(
        &mut self,
        map: &str,
        at: Vec2,
        portals: &[xlqy_core::Portal],
    ) -> Vec<String> {
        if self.map != map {
            self.map = map.to_owned();
            self.warmed.clear();
        }
        if map.is_empty() || !at.is_finite() {
            return Vec::new();
        }
        let mut due = Vec::new();
        for portal in portals {
            if self.warmed.len() >= MAX_PER_VISIT {
                break;
            }
            let distance = at.distance(Vec2::new(portal.x as f32, portal.y as f32));
            if portal.to.is_empty() || portal.to == map || distance > RADIUS {
                continue;
            }
            if self.warmed.insert(portal.to.clone()) {
                due.push(portal.to.clone());
            }
        }
        due
    }
}

static VISIT: Mutex<Visit> = Mutex::new(Visit {
    map: String::new(),
    warmed: BTreeSet::new(),
});

/// Called with the drawn map each frame.
pub(crate) fn warm(map: &str, at: Vec2, portals: &[xlqy_core::Portal]) {
    let due = VISIT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .due(map, at, portals);
    for destination in due {
        crate::net::prefetch_map(&destination);
    }
}
