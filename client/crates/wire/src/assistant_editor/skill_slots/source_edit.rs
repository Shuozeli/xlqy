use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::{assistant::AssistantSkillEdit as Edit, AssistantQuickSlot};

impl AssistantConfigEditor {
    pub fn edit_skill(&mut self, edit: Edit) {
        if !self.editable() {
            return;
        }
        let (support, index) = match edit {
            Edit::Select { support, index, .. }
            | Edit::Enabled { support, index, .. }
            | Edit::Interval { support, index, .. } => (support, index),
        };
        if index >= super::skill_slot_count(support) {
            return;
        }
        // A missing legacy row is not silently executed. Only an explicit UI
        // edit materializes it. Preserve existing rows and disabled choices.
        let existed = self.skill_slot(support, index).is_some();
        if !existed {
            self.set_skill_slot(
                support,
                index,
                Some(AssistantQuickSlot::ALL[index + if support { 6 } else { 0 }]),
            );
            if let Some(slot) = if support {
                self.draft.support_skills.get_mut(index)
            } else {
                self.draft.attack_skills.get_mut(index)
            } {
                slot.disabled = true;
            }
        }
        match edit {
            Edit::Select { key, .. } => self.set_skill_slot(support, index, Some(key)),
            Edit::Enabled { enabled, .. } => {
                let slot = if support {
                    &mut self.draft.support_skills[index]
                } else {
                    &mut self.draft.attack_skills[index]
                };
                if slot.quick_slot.is_some() && slot.skill_id.is_empty() && slot.disabled == enabled
                {
                    slot.disabled = !enabled;
                    self.mark_dirty();
                }
            }
            Edit::Interval { seconds, .. } => {
                self.set_skill_interval_seconds(support, index, seconds)
            }
        }
    }
}
