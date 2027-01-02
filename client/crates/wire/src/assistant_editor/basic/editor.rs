use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::assistant::basic::Edit;

impl AssistantConfigEditor {
    pub fn edit_basic(&mut self, edit: Edit) {
        if !self.editable() {
            return;
        }
        let before = self.draft.clone();
        match edit {
            Edit::AutoTeam(value) => self.draft.auto_team = value,
            Edit::AutoRepair(value) => self.draft.auto_repair = value,
            Edit::AutoOpenPackage(value) => self.draft.auto_open_package = value,
            Edit::AutoCapture(value) => self.draft.auto_capture = value,
            Edit::AutoOpenTreasure(value) => self.draft.auto_open_treasure = value,
        }
        if self.draft != before {
            self.mark_dirty();
        }
    }
}
