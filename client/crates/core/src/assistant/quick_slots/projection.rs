use super::AssistantQuickSlot;
use crate::{assistant::AssistantSkillLoadoutObservation, SkillEntry};

#[derive(Clone, Debug, PartialEq)]
pub struct AssistantQuickSkillChoice<'a> {
    pub slot: AssistantQuickSlot,
    pub label: &'static str,
    pub skill: Option<&'a SkillEntry>,
}

impl AssistantSkillLoadoutObservation {
    /// The first two lookups in KmSpc::UseSkill: quick slot, then learned list.
    /// Empty/deleted bindings do not fall back to the catalogue or basic attack.
    /// This is identity resolution only; normal cast validation still decides
    /// level, active/passive, cooldown, profession, resources and target rules.
    pub fn resolve_assistant_quick_slot(&self, slot: AssistantQuickSlot) -> Option<&SkillEntry> {
        let id = &self.quick_skill_ids[slot.index()];
        if id.is_empty() {
            return None;
        }
        self.skills.iter().find(|skill| skill.skill_id == *id)
    }

    /// Both attack and auxiliary combo boxes always contain the same ten keys,
    /// including empty slots. Attack/auxiliary means where the cast is aimed,
    /// not a filter over the skill catalogue.
    pub fn assistant_quick_choices(&self) -> [AssistantQuickSkillChoice<'_>; 10] {
        AssistantQuickSlot::ALL.map(|slot| AssistantQuickSkillChoice {
            slot,
            label: slot.label(),
            skill: self.resolve_assistant_quick_slot(slot),
        })
    }
}
