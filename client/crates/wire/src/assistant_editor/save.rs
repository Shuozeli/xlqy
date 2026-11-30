//! The typed `C2sAssistantUpdateConfig` frame for the editor's draft.

use super::AssistantConfigEditor;

impl AssistantConfigEditor {
    /// Encodes the current draft as a save based on the editor's revision.
    /// Call after `begin_save(request_id)` succeeded. `run_id` is the active
    /// run (0 while idle) and `runtime_revision` the last runtime revision.
    pub fn encode_save(&self, request_id: u64, run_id: u64, runtime_revision: u64) -> Vec<u8> {
        crate::encode_assistant_config(
            request_id,
            run_id,
            runtime_revision,
            self.base_revision,
            self.config_version.max(1),
            &self.draft,
        )
    }
}
