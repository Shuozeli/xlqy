//! 挂机设置 page projections: 目标过滤, 自动打坐/逃跑, 效率保护, 自动聊天.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;
use xlqy_core::assistant::filters::MONSTER_GRADES;
use xlqy_core::assistant::protection::{Color, Resource};
use xlqy_wire::assistant_editor::AssistantConfigEditor;

use super::ToggleView;
use crate::game::{
    CHAT_CHANNELS, EFFICIENCY_INTERVALS, ESCAPE_COLORS, filter_groups, MEDITATION_RESOURCES,
};

/// One 目标过滤 group (name list).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct FilterGroupView {
    /// Activity code sent back (0 拾取, 4 打怪, 2 采集, 3 挖矿).
    pub activity: u32,
    pub title: String,
    pub caption: String,
    pub enabled: bool,
    /// One name per line.
    pub lines: String,
}

/// Old rules that cannot be shown as a name list (kept as they are).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct LegacyFilterView {
    pub activity: u32,
    pub title: String,
    pub details: Vec<String>,
}

/// One 自动打坐 row: below `threshold` % sit down.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct ThresholdRowView {
    pub label: String,
    pub enabled: bool,
    pub threshold: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct AssistantPagesView {
    /// Empty while legacy rules are shown instead (`legacy_filters`).
    pub filters: Vec<FilterGroupView>,
    pub legacy_filters: Vec<LegacyFilterView>,
    /// 白/绿/蓝/紫/金怪 that 自动打怪 attacks; `key` is the row index.
    pub attack_grades: Vec<ToggleView>,
    pub meditation: Vec<ThresholdRowView>,
    /// 遇绿/蓝/紫/金怪逃跑; `key` is the row index.
    pub escape: Vec<ToggleView>,
    pub efficiency_enabled: bool,
    pub efficiency_interval: i32,
    pub efficiency_intervals: Vec<i32>,
    pub chat_enabled: bool,
    /// Index into `chat_channels`.
    pub chat_channel: u32,
    pub chat_channels: Vec<String>,
    pub chat_interval: u32,
    /// One sentence per line, said in turn.
    pub chat_lines: String,
}

pub fn project_assistant_pages(editor: &AssistantConfigEditor) -> AssistantPagesView {
    let draft = &editor.draft;
    let filter_view = editor.filter_view();
    let meditation = |resource| match resource {
        Resource::Life => &draft.meditation.life,
        Resource::Thew => &draft.meditation.thew,
        Resource::Mana => &draft.meditation.mana,
        Resource::PetLife => &draft.meditation.pet_life,
    };
    let escape = |color| match color {
        Color::Green => draft.escape.green,
        Color::Blue => draft.escape.blue,
        Color::Purple => draft.escape.purple,
        Color::Gold => draft.escape.gold,
    };
    AssistantPagesView {
        filters: if filter_view.legacy.is_empty() {
            filter_groups()
                .iter()
                .map(|&(kind, title, caption)| {
                    let filter = filter_view.config.get(kind);
                    FilterGroupView {
                        activity: u32::from(kind.activity()),
                        title: title.into(),
                        caption: caption.into(),
                        enabled: filter.enabled,
                        lines: filter.lines.join("\n"),
                    }
                })
                .collect()
        } else {
            Vec::new()
        },
        attack_grades: MONSTER_GRADES
            .iter()
            .enumerate()
            .map(|(index, &(grade, label))| ToggleView {
                key: index.to_string(),
                label: label.into(),
                on: filter_view.config.attacks_grade(grade),
                note: String::new(),
            })
            .collect(),
        legacy_filters: filter_view
            .legacy
            .into_iter()
            .map(|group| LegacyFilterView {
                activity: u32::from(group.activity),
                title: group.title,
                details: group.details,
            })
            .collect(),
        meditation: MEDITATION_RESOURCES
            .iter()
            .map(|&(resource, label)| ThresholdRowView {
                label: label.into(),
                enabled: meditation(resource).enabled,
                threshold: meditation(resource).threshold_percent,
            })
            .collect(),
        escape: ESCAPE_COLORS
            .iter()
            .enumerate()
            .map(|(index, &(color, label))| ToggleView {
                key: index.to_string(),
                label: label.into(),
                on: escape(color),
                note: String::new(),
            })
            .collect(),
        efficiency_enabled: draft.efficiency.enabled,
        efficiency_interval: draft.efficiency.interval_seconds,
        efficiency_intervals: EFFICIENCY_INTERVALS.to_vec(),
        chat_enabled: draft.chat.enabled,
        chat_channel: u32::from(draft.chat.channel),
        chat_channels: CHAT_CHANNELS.iter().map(|&name| name.into()).collect(),
        chat_interval: draft.chat.interval_seconds,
        chat_lines: draft.chat.lines.join("\n"),
    }
}
