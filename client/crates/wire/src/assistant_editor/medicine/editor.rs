use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::assistant::medicine::{Edit, Resource, Rule};

impl AssistantConfigEditor {
    pub fn edit_medicine(&mut self, edit: Edit) {
        if !self.editable() {
            return;
        }
        match edit {
            Edit::Master(enabled) => self.set_medicine_enabled(enabled),
            Edit::Enabled(resource, enabled) => {
                let mut rule = self.draft.medicine.rule(resource).clone();
                rule.enabled = enabled;
                self.set_medicine_rule(resource, rule);
            }
            Edit::Threshold(resource, value) => {
                let mut rule = self.draft.medicine.rule(resource).clone();
                rule.threshold_percent = value;
                self.set_medicine_rule(resource, rule);
            }
            Edit::Interval(resource, value) => {
                let mut rule = self.draft.medicine.rule(resource).clone();
                rule.interval_seconds = value;
                self.set_medicine_rule(resource, rule);
            }
            Edit::ItemName(resource, value) => {
                let mut rule = self.draft.medicine.rule(resource).clone();
                rule.item_name = value;
                self.set_medicine_rule(resource, rule);
            }
        }
    }

    pub fn set_medicine_enabled(&mut self, enabled: bool) {
        if self.saving {
            return;
        }
        if self.draft.medicine.enabled != enabled {
            self.draft.medicine.enabled = enabled;
            self.mark_dirty();
        }
    }

    pub fn set_medicine_rule(&mut self, resource: Resource, rule: Rule) {
        if self.saving {
            return;
        }
        let current = self.draft.medicine.rule_mut(resource);
        if *current != rule {
            *current = rule;
            self.mark_dirty();
        }
    }
}
