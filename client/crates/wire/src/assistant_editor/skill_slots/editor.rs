use super::skill_slot_count;
use crate::assistant_editor::AssistantConfigEditor;
use crate::AssistantSkillSlotState;

impl AssistantConfigEditor {
    fn slots_mut(&mut self, support: bool) -> &mut Vec<AssistantSkillSlotState> {
        if support {
            &mut self.draft.support_skills
        } else {
            &mut self.draft.attack_skills
        }
    }

    pub fn skill_slot(&self, support: bool, index: usize) -> Option<&AssistantSkillSlotState> {
        if support {
            &self.draft.support_skills
        } else {
            &self.draft.attack_skills
        }
        .get(index)
    }

    pub fn set_skill_slot(
        &mut self,
        support: bool,
        index: usize,
        key: Option<xlqy_core::AssistantQuickSlot>,
    ) {
        if self.saving || index >= skill_slot_count(support) {
            return;
        }
        let slots = self.slots_mut(support);
        match key {
            Some(key) => {
                slots.resize_with(slots.len().max(index + 1), || AssistantSkillSlotState {
                    disabled: true,
                    min_interval_ms: if support { 30_000 } else { 3_000 },
                    ..Default::default()
                });
                let slot = &mut slots[index];
                if slot.quick_slot.is_none() && slot.skill_id.is_empty() {
                    slot.disabled = false;
                }
                slot.quick_slot = Some(key.index() as u8);
                slot.skill_id.clear();
            }
            None if index < slots.len() => {
                slots[index].skill_id.clear();
                slots[index].quick_slot = None;
                slots[index].disabled = true;
            }
            _ => return,
        }
        self.mark_dirty();
    }

    pub fn toggle_skill_slot(&mut self, support: bool, index: usize) {
        if self.saving || index >= skill_slot_count(support) {
            return;
        }
        let Some(slot) = self.slots_mut(support).get_mut(index) else {
            return;
        };
        if slot.quick_slot.is_none() || !slot.skill_id.is_empty() {
            return;
        }
        slot.disabled = !slot.disabled;
        self.mark_dirty();
    }

    pub fn set_skill_interval_seconds(&mut self, support: bool, index: usize, seconds: u32) {
        if self.saving {
            return;
        }
        let Some(slot) = self.slots_mut(support).get_mut(index) else {
            return;
        };
        let interval = seconds.saturating_mul(1_000);
        if slot.min_interval_ms != interval {
            slot.min_interval_ms = interval;
            self.mark_dirty();
        }
    }
}
