//! Per-actor state the registry keeps between frames, bounded by the
//! snapshot: an actor that left it is forgotten, so a long session that sees
//! thousands of distinct actors (source-script spawns get a fresh id each
//! time) does not keep one entry per actor ever drawn.

use bevy::platform::collections::HashSet;

use crate::ui;

impl super::WorldVisualRegistry {
    pub(crate) fn forget_absent_actors(&mut self, entities: &[ui::Entity]) {
        let present: HashSet<&str> = entities.iter().map(|entity| entity.id.as_str()).collect();
        self.actor_states.retain(|id, _| present.contains(id.as_str()));
        self.corpse_fade.retain(|id| present.contains(id));
    }
    /// What drawing the actors also observes, for updates that draw nothing
    /// (`world_sync::track_unseen_world`): a chat line, a death or a new pose
    /// that happens meanwhile is dated now, not when the window comes back.
    pub(crate) fn track_unseen_actors(&mut self, world: &ui::WorldSnapshot, seconds: f64, now_ms: u64) {
        self.overhead_chat.observe(&world.chat_log, seconds);
        self.local_death
            .phase_ms(&world.char.name, world.char.dead, true, now_ms);
        self.forget_absent_actors(&world.entities);
        for entity in &world.entities {
            self.actor_state_phase_ms(&entity.id, entity.state, now_ms);
            let fades = entity.sprite.as_ref().is_some_and(|sprite| sprite.corpse_fades);
            self.corpse_fade.observe(&entity.id, entity.state, fades, now_ms);
        }
    }
}
