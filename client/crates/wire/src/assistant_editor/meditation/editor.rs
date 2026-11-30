use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::assistant::meditation::Config;

impl AssistantConfigEditor {
    /// Local draft only. A real save and matching newer broadcast are required
    /// before these values become the server-owned configuration.
    pub fn set_meditation(&mut self, config: Config) {
        if !self.editable() || self.draft.meditation == config {
            return;
        }
        self.draft.meditation = config;
        self.mark_dirty();
    }
}
