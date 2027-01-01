use crate::assistant_editor::AssistantConfigEditor;
use crate::{AssistantConfigState, AssistantTargetFilterState};
use xlqy_core::assistant::filters::{Config, LegacyGroup, NameFilter, View};

pub(super) fn project(config: &AssistantConfigState) -> View {
    let mut view = View {
        combat_enabled: config.activities.iter().any(|a| a.kind == 4 && a.enabled),
        config: Config::default(),
        legacy: vec![],
    };
    for activity in &config.activities {
        let filter = &activity.filter;
        let advanced = !filter.include_template_ids.is_empty()
            || !filter.exclude_template_ids.is_empty()
            || !filter.exclude_exact_names.is_empty()
            || (!filter.excluded_monster_grades.is_empty()
                && (activity.kind != 4 || filter.name_filter_enabled.is_none()))
            || filter.boss_policy != 0
            || !filter.preferences.is_empty();
        let legacy = advanced
            || (filter.name_filter_enabled.is_none() && !filter.include_exact_names.is_empty())
            || (activity.kind == 1 && filter.name_filter_enabled.is_some());
        if legacy {
            view.legacy.push(LegacyGroup {
                activity: activity.kind,
                title: match activity.kind {
                    0 => xlqy_core::tr!("拾取"),
                    1 => "剥取",
                    2 => "采集",
                    3 => xlqy_core::tr!("挖矿"),
                    4 => xlqy_core::tr!("打怪"),
                    _ => xlqy_core::tr!("未知活动"),
                }
                .into(),
                details: details(filter),
            });
            continue;
        }
        let value = NameFilter {
            enabled: filter.name_filter_enabled.unwrap_or(false),
            lines: filter.include_exact_names.clone(),
        };
        match activity.kind {
            0 => view.config.pickup = value,
            4 => {
                view.config.combat = value;
                view.config.excluded_grades = filter.excluded_monster_grades.clone();
                view.config.excluded_grades.sort_unstable();
                view.config.excluded_grades.dedup();
            }
            2 => view.config.gather = value,
            3 => view.config.mine = value,
            _ => (),
        }
    }
    view
}

fn details(filter: &AssistantTargetFilterState) -> Vec<String> {
    let mut rows = Vec::new();
    for (label, values) in [
        (xlqy_core::tr!("包含名称"), &filter.include_exact_names),
        (xlqy_core::tr!("排除名称"), &filter.exclude_exact_names),
        (xlqy_core::tr!("包含ID"), &filter.include_template_ids),
        (xlqy_core::tr!("排除ID"), &filter.exclude_template_ids),
    ] {
        for (index, value) in values.iter().enumerate() {
            rows.push(format!("{label} {}：{value:?}", index + 1));
        }
    }
    if !filter.excluded_monster_grades.is_empty() {
        rows.push(xlqy_core::tr!("排除品质：{:?}", filter.excluded_monster_grades));
    }
    if filter.boss_policy != 0 {
        rows.push(xlqy_core::tr!("BOSS策略：{}", filter.boss_policy));
    }
    for preference in &filter.preferences {
        rows.push(xlqy_core::tr!(
            "优先级{}：ID={:?} 名称={:?} 品质={} BOSS={}",
            preference.priority,
            preference.template_id,
            preference.exact_name,
            preference.monster_grade,
            preference.boss_kind
        ));
    }
    rows.push(xlqy_core::tr!("旧开关声明：{:?}", filter.name_filter_enabled));
    rows
}

impl AssistantConfigEditor {
    pub fn saved_filters_ready(&self) -> bool {
        project(&self.saved).legacy.is_empty()
    }
    pub fn filter_view(&self) -> View {
        project(&self.draft)
    }
}
