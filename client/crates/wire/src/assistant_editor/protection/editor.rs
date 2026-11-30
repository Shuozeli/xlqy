use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::assistant::{
    meditation,
    protection::{Color, Edit, Resource},
};

fn rule(config: &mut meditation::Config, resource: Resource) -> &mut meditation::Rule {
    match resource {
        Resource::Life => &mut config.life,
        Resource::Thew => &mut config.thew,
        Resource::Mana => &mut config.mana,
        Resource::PetLife => &mut config.pet_life,
    }
}

impl AssistantConfigEditor {
    pub fn edit_protection(&mut self, edit: Edit) {
        if !self.editable() {
            return;
        }
        let before = self.draft.clone();
        match edit {
            Edit::MeditationMaster(value) => self.draft.meditation.enabled = value,
            Edit::MeditationEnabled(resource, value) => {
                rule(&mut self.draft.meditation, resource).enabled = value
            }
            Edit::MeditationThreshold(resource, value) => {
                rule(&mut self.draft.meditation, resource).threshold_percent = value
            }
            Edit::EscapeMaster(value) => self.draft.escape.enabled = value,
            Edit::EscapeColor(color, value) => {
                *match color {
                    Color::Green => &mut self.draft.escape.green,
                    Color::Blue => &mut self.draft.escape.blue,
                    Color::Purple => &mut self.draft.escape.purple,
                    Color::Gold => &mut self.draft.escape.gold,
                } = value
            }
            Edit::AutoMount(value) => self.draft.auto_mount = value,
            Edit::EfficiencyEnabled(value) => self.draft.efficiency.enabled = value,
            Edit::EfficiencyInterval(value) => self.draft.efficiency.interval_seconds = value,
        }
        if self.draft != before {
            self.mark_dirty();
        }
    }
}
