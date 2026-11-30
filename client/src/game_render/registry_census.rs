//! Sizes of the world-visual registry maps for the resource probe
//! (test-only observability; serialized only by `runtime::resource_probe`).

#[derive(Debug, serde::Serialize)]
pub(crate) struct RegistryCensus {
    entities: usize,
    signatures: usize,
    images: usize,
    prepared_local: usize,
    prepared_map: usize,
    prepared_remote: usize,
    prepared_sheets: usize,
    displayed_images: usize,
    pub(crate) actor_states: usize,
    pose_clock: usize,
    pub(crate) one_shot_clips: usize,
    pub(crate) corpse_fade: usize,
    overhead_chat: usize,
}

impl super::WorldVisualRegistry {
    pub(crate) fn census(&self) -> RegistryCensus {
        RegistryCensus {
            entities: self.entities.len(),
            signatures: self.signatures.len(),
            images: self.images.len(),
            prepared_local: self.prepared_images.len(),
            prepared_map: self.prepared_map_images.len(),
            prepared_remote: self.prepared_remote_images.len(),
            prepared_sheets: self.prepared_remote_sheets.len(),
            displayed_images: self.displayed_images.len(),
            actor_states: self.actor_states.len(),
            pose_clock: self.pose_clock.len(),
            one_shot_clips: self.one_shot_clips.len(),
            corpse_fade: self.corpse_fade.len(),
            overhead_chat: self.overhead_chat.len(),
        }
    }
}
