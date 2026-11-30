//! Whether the draft may be sent as a save.

use super::{skill_slot_count, AssistantConfigEditor};

impl AssistantConfigEditor {
    pub fn can_save(&self) -> bool {
        self.initialized
            && self.dirty
            && !self.saving
            && !self.conflict
            && self.filter_popup.is_none()
            && self.skill_picker.is_none()
            && self.validation_error().is_none()
    }

    pub fn validation_error(&self) -> Option<&'static str> {
        if !self.initialized {
            return Some(xlqy_core::tr!("尚未同步服务端配置"));
        }
        if self.conflict {
            return Some(xlqy_core::tr!("服务端配置已变化，请先重新载入"));
        }
        if self.config_version != xlqy_core::assistant::CONFIG_SCHEMA_VERSION {
            return Some(xlqy_core::tr!("不支持的助手配置版本"));
        }
        if !self.filter_view().legacy.is_empty() {
            return Some(xlqy_core::tr!("旧过滤规则不能直接运行，请在过滤助手页明确处理；原数据尚未删除"));
        }
        if self
            .draft
            .attack_skills
            .iter()
            .chain(&self.draft.support_skills)
            .any(|slot| !slot.skill_id.is_empty())
        {
            return Some(xlqy_core::tr!("旧助手技能配置需要重新选择 F1–F10 快捷键"));
        }
        if self.draft.attack_skills.len() > skill_slot_count(false)
            || self.draft.support_skills.len() > skill_slot_count(true)
        {
            return Some(xlqy_core::tr!("攻击技能最多六个，辅助技能最多四个"));
        }
        if self
            .draft
            .attack_skills
            .iter()
            .chain(&self.draft.support_skills)
            .any(|slot| {
                slot.quick_slot.is_some_and(|index| index >= 10)
                    || (!slot.disabled && slot.quick_slot.is_none())
            })
        {
            return Some(xlqy_core::tr!("技能槽必须选择 F1–F10 快捷键"));
        }
        None
    }
}
