//! 挂机设置 form projection from the shared assistant config editor.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;
use xlqy_wire::assistant_editor::{
    skill_slot_count, AssistantConfigEditor, BasicToggle, ACTIVITY_ORDER,
};

use crate::game::MEDICINE_RESOURCES;

/// One checkbox; `key` is the activity kind or the `BasicToggle` key.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct ToggleView {
    pub key: String,
    pub label: String,
    pub on: bool,
    /// Extra text (the activity's target filter summary).
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct MedicineRowView {
    pub label: String,
    pub enabled: bool,
    pub threshold: i32,
    pub interval: i32,
    pub item: String,
}

/// One 攻击/辅助 skill slot: `quick` 0..9 = F1..F10, -1 = 未设置.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SkillSlotView {
    pub quick: i32,
    pub interval_seconds: u32,
    pub disabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct AssistantConfigView {
    pub synchronized: bool,
    pub editable: bool,
    pub dirty: bool,
    pub saving: bool,
    pub can_save: bool,
    pub feedback: String,
    /// Why the draft cannot be saved yet (empty when it can).
    pub problem: String,
    pub activities: Vec<ToggleView>,
    pub basics: Vec<ToggleView>,
    pub medicine_enabled: bool,
    pub medicine: Vec<MedicineRowView>,
    pub meditation_enabled: bool,
    pub escape_enabled: bool,
    pub attack_slots: Vec<SkillSlotView>,
    pub support_slots: Vec<SkillSlotView>,
    /// 目标过滤, 打坐/逃跑 rows, 效率保护, 自动聊天.
    pub pages: super::AssistantPagesView,
}

fn slots(editor: &AssistantConfigEditor, support: bool) -> Vec<SkillSlotView> {
    (0..skill_slot_count(support))
        .map(|index| match editor.skill_slot(support, index) {
            Some(slot) => SkillSlotView {
                quick: slot.quick_slot.map_or(-1, i32::from),
                interval_seconds: slot.min_interval_ms / 1_000,
                disabled: slot.disabled,
            },
            None => SkillSlotView {
                quick: -1,
                interval_seconds: if support { 30 } else { 3 },
                disabled: true,
            },
        })
        .collect()
}

pub fn project_assistant_config(editor: &AssistantConfigEditor) -> AssistantConfigView {
    if !editor.initialized {
        return AssistantConfigView {
            feedback: xlqy_core::tr!("尚未同步服务端配置").into(),
            ..Default::default()
        };
    }
    let draft = &editor.draft;
    AssistantConfigView {
        synchronized: true,
        editable: editor.editable(),
        dirty: editor.dirty,
        saving: editor.saving,
        can_save: editor.can_save(),
        feedback: editor.feedback.clone(),
        problem: editor.validation_error().unwrap_or_default().to_owned(),
        activities: ACTIVITY_ORDER
            .iter()
            .map(|&(kind, label)| ToggleView {
                key: kind.to_string(),
                label: label.into(),
                on: editor.activity_enabled(kind),
                note: editor.filter_summary(kind),
            })
            .collect(),
        basics: BasicToggle::ALL
            .iter()
            .map(|&toggle| ToggleView {
                key: toggle.key().into(),
                label: toggle.label().into(),
                on: editor.basic_toggle(toggle),
                note: String::new(),
            })
            .collect(),
        medicine_enabled: draft.medicine.enabled,
        medicine: MEDICINE_RESOURCES
            .iter()
            .map(|&(resource, label)| {
                let rule = draft.medicine.rule(resource);
                MedicineRowView {
                    label: label.into(),
                    enabled: rule.enabled,
                    threshold: rule.threshold_percent,
                    interval: rule.interval_seconds,
                    item: rule.item_name.clone(),
                }
            })
            .collect(),
        meditation_enabled: draft.meditation.enabled,
        escape_enabled: draft.escape.enabled,
        attack_slots: slots(editor, false),
        support_slots: slots(editor, true),
        pages: super::project_assistant_pages(editor),
    }
}
