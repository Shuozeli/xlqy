//! Per-actor state the registry keeps between frames, bounded by the
//! snapshot: an actor that left it is forgotten, so a long session that sees
//! thousands of distinct actors (source-script spawns get a fresh id each
//! time) does not keep one entry per actor ever drawn.

use std::collections::HashSet;

use crate::ui;

impl super::WorldVisualRegistry {
    pub(crate) fn forget_absent_actors(&mut self, entities: &[ui::Entity]) {
        let present: HashSet<&str> = entities.iter().map(|entity| entity.id.as_str()).collect();
        self.actor_states.retain(|id, _| present.contains(id.as_str()));
        self.corpse_fade.retain(|id| present.contains(id));
    }
}
