//! World-activity switches, the transitional filter popup and the skill
//! picker.

use super::{AssistantConfigEditor, FilterPopupDraft, SkillPickerDraft};
use crate::{AssistantActivityConfigState, AssistantTargetFilterState};

impl AssistantConfigEditor {
    pub fn activity_enabled(&self, kind: u8) -> bool {
        self.activity(kind).is_some_and(|activity| activity.enabled)
    }

    pub fn set_activity_enabled(&mut self, kind: u8, enabled: bool) {
        if !self.editable() {
            return;
        }
        let activity = self.ensure_activity(kind);
        if activity.enabled != enabled {
            activity.enabled = enabled;
            self.mark_dirty();
        }
    }

    pub fn filter_summary(&self, kind: u8) -> String {
        let Some(filter) = self.activity(kind).map(|activity| &activity.filter) else {
            return xlqy_core::tr!("全部目标").to_string();
        };
        let mut parts = Vec::new();
        if filter.name_filter_enabled != Some(false) {
            let count = filter.include_exact_names.iter().filter(|s| !s.trim().is_empty()).count();
            if count > 0 {
                parts.push(xlqy_core::tr!("仅 {} 项", count));
            } else if filter.name_filter_enabled == Some(true) {
                parts.push(xlqy_core::tr!("名称名单为空").to_owned());
            }
        }
        let excluded = filter.exclude_exact_names.len() + filter.excluded_monster_grades.len();
        if excluded > 0 {
            parts.push(xlqy_core::tr!(fmt "排除 {excluded} 项"));
        }
        if filter.boss_policy == 1 {
            parts.push(xlqy_core::tr!("不含 BOSS").to_string());
        } else if filter.boss_policy == 2 {
            parts.push(xlqy_core::tr!("仅 BOSS").to_string());
        }
        if parts.is_empty() {
            xlqy_core::tr!("全部目标").to_string()
        } else {
            parts.join(" · ")
        }
    }

    pub fn open_filter_popup(&mut self, kind: u8) {
        let filter = self
            .activity(kind)
            .map(|activity| activity.filter.clone())
            .unwrap_or_default();
        self.filter_popup = Some(FilterPopupDraft::new(kind, filter));
    }

    pub fn cancel_filter_popup(&mut self) {
        self.filter_popup = None;
    }

    pub fn apply_filter_popup(&mut self) {
        if !self.editable() {
            return;
        }
        let Some(mut popup) = self.filter_popup.take() else {
            return;
        };
        popup.normalize_inputs();
        let activity = self.ensure_activity(popup.kind);
        if activity.filter != popup.filter {
            activity.filter = popup.filter;
            self.mark_dirty();
        }
    }

    pub fn open_skill_picker(&mut self, support: bool, index: usize) {
        self.skill_picker = Some(SkillPickerDraft {
            support,
            index,
            query: String::new(),
        });
    }

    pub fn cancel_skill_picker(&mut self) {
        self.skill_picker = None;
    }

    fn activity(&self, kind: u8) -> Option<&AssistantActivityConfigState> {
        self.draft
            .activities
            .iter()
            .find(|activity| activity.kind == kind)
    }

    pub(super) fn ensure_activity(&mut self, kind: u8) -> &mut AssistantActivityConfigState {
        if let Some(index) = self
            .draft
            .activities
            .iter()
            .position(|activity| activity.kind == kind)
        {
            return &mut self.draft.activities[index];
        }
        self.draft.activities.push(AssistantActivityConfigState {
            kind,
            enabled: false,
            filter: AssistantTargetFilterState::default(),
        });
        self.draft.activities.last_mut().expect("activity appended")
    }
}
