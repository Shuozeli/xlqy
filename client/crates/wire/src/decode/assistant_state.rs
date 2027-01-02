use super::enum_maps::{boss_kind, monster_grade, s};
use crate::proto::wrapper::xlqy3::proto as p;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantServerState {
    pub run_id: u64,
    pub runtime_revision: u64,
    pub config_revision: u64,
    pub started_at_server_ms: Option<u64>,
    pub phase: u8,
    pub run_checkbox_checked: bool,
    pub reason: u8,
    pub target_entity_id: String,
    pub current_skill_id: String,
    pub config_version: u32,
    pub validated_config: Option<AssistantConfigState>,
    pub statistics: Option<AssistantStatisticsState>,
}

/// `Default` lives in `assistant_config_default` (show_life defaults ON).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantConfigState {
    pub activities: Vec<AssistantActivityConfigState>,
    pub attack_skills: Vec<AssistantSkillSlotState>,
    pub support_skills: Vec<AssistantSkillSlotState>,
    pub medicine: xlqy_core::assistant::medicine::Config,
    pub meditation: xlqy_core::assistant::meditation::Config,
    pub escape: xlqy_core::assistant::escape::Config,
    pub auto_mount: bool,
    pub chat: xlqy_core::assistant::chat::Config,
    pub auto_team: bool,
    pub auto_repair: bool,
    pub auto_open_package: bool,
    pub efficiency: xlqy_core::assistant::protection::EfficiencyConfig,
    /// Original CheckBox15 / `[基本设置]生命显示` (schema v12).
    pub show_life: bool,
    /// Remake-only 自动捕捉 (schema v13; no original control).
    pub auto_capture: bool,
    /// Remake-only 自动开宝箱 (no original control).
    pub auto_open_treasure: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssistantActivityConfigState {
    pub kind: u8,
    pub enabled: bool,
    pub filter: AssistantTargetFilterState,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssistantTargetFilterState {
    pub name_filter_enabled: Option<bool>,
    pub include_template_ids: Vec<String>,
    pub exclude_template_ids: Vec<String>,
    pub include_exact_names: Vec<String>,
    pub exclude_exact_names: Vec<String>,
    pub excluded_monster_grades: Vec<u8>,
    pub boss_policy: u8,
    pub preferences: Vec<AssistantTargetPreferenceState>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssistantTargetPreferenceState {
    pub template_id: String,
    pub exact_name: String,
    pub monster_grade: u8,
    pub boss_kind: u8,
    pub priority: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssistantSkillSlotState {
    pub disabled: bool,
    pub quick_slot: Option<u8>,
    pub skill_id: String,
    pub min_interval_ms: u32,
    pub condition: AssistantSkillConditionState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantSkillConditionState {
    pub min_nearby_targets: u16,
    pub target_life_below_percent: u8,
    pub actor_life_above_percent: u8,
    pub actor_mana_above_percent: u8,
    pub actor_thew_above_percent: u8,
    pub boss_only: bool,
    pub require_buff_absent: String,
}

impl Default for AssistantSkillConditionState {
    fn default() -> Self {
        Self {
            min_nearby_targets: 1,
            target_life_below_percent: 100,
            actor_life_above_percent: 0,
            actor_mana_above_percent: 0,
            actor_thew_above_percent: 0,
            boss_only: false,
            require_buff_absent: String::new(),
        }
    }
}

pub type AssistantStatisticsState = xlqy_core::assistant::statistics::Snapshot;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantControlResult {
    pub client_request_id: u64,
    pub run_id: u64,
    pub runtime_revision: u64,
    pub config_revision: u64,
    pub kind: u8,
    pub reason: String,
}

pub(super) fn assistant_strings(
    values: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>>,
) -> Vec<String> {
    values
        .map(|values| values.iter().map(str::to_owned).collect())
        .unwrap_or_default()
}

pub(crate) fn assistant_config(config: p::AssistantConfig<'_>) -> AssistantConfigState {
    let activities = config
        .activities()
        .map(|activities| {
            activities
                .iter()
                .map(|activity| {
                    let filter = activity.filter();
                    AssistantActivityConfigState {
                        kind: activity.kind().0,
                        enabled: activity.enabled(),
                        filter: filter
                            .map(|filter| AssistantTargetFilterState {
                                name_filter_enabled: filter.name_filter_enabled(),
                                include_template_ids: assistant_strings(
                                    filter.include_template_ids(),
                                ),
                                exclude_template_ids: assistant_strings(
                                    filter.exclude_template_ids(),
                                ),
                                include_exact_names: assistant_strings(
                                    filter.include_exact_names(),
                                ),
                                exclude_exact_names: assistant_strings(
                                    filter.exclude_exact_names(),
                                ),
                                excluded_monster_grades: filter
                                    .excluded_monster_grades()
                                    .map(|values| values.iter().map(|value| value.0).collect())
                                    .unwrap_or_default(),
                                boss_policy: filter.boss_policy().0,
                                preferences: filter
                                    .preferences()
                                    .map(|preferences| {
                                        preferences
                                            .iter()
                                            .map(|preference| AssistantTargetPreferenceState {
                                                template_id: s(preference.template_id()),
                                                exact_name: s(preference.exact_name()),
                                                monster_grade: preference.monster_grade().0,
                                                boss_kind: preference.boss_kind().0,
                                                priority: preference.priority(),
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                            })
                            .unwrap_or_default(),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let decode_slots = |slots: Option<
        flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<p::AssistantSkillSlot<'_>>>,
    >| {
        slots
            .map(|slots| {
                slots
                    .iter()
                    .map(|slot| {
                        let condition = slot.condition();
                        AssistantSkillSlotState {
                            disabled: slot.disabled(),
                            quick_slot: (slot.quick_slot() != 255).then_some(slot.quick_slot()),
                            skill_id: s(slot.skill_id()),
                            min_interval_ms: slot.min_interval_ms(),
                            condition: condition
                                .map(|condition| AssistantSkillConditionState {
                                    min_nearby_targets: condition.min_nearby_targets(),
                                    target_life_below_percent: condition
                                        .target_life_below_percent(),
                                    actor_life_above_percent: condition.actor_life_above_percent(),
                                    actor_mana_above_percent: condition.actor_mana_above_percent(),
                                    actor_thew_above_percent: condition.actor_thew_above_percent(),
                                    boss_only: condition.boss_only(),
                                    require_buff_absent: s(condition.require_buff_absent()),
                                })
                                .unwrap_or_default(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let efficiency = config
        .efficiency()
        .map(
            |efficiency| xlqy_core::assistant::protection::EfficiencyConfig {
                enabled: efficiency.enabled(),
                interval_seconds: efficiency.interval_seconds(),
            },
        )
        .unwrap_or_default();
    AssistantConfigState {
        activities,
        attack_skills: decode_slots(config.attack_skills()),
        support_skills: decode_slots(config.support_skills()),
        medicine: crate::assistant_medicine::decode(config.medicine()),
        meditation: crate::assistant_meditation::decode(config.meditation()),
        escape: crate::assistant_escape::decode(config.escape()),
        auto_mount: config.auto_mount(),
        chat: crate::assistant_chat::decode(config.chat()),
        auto_team: config.auto_team(),
        auto_repair: config.auto_repair(),
        auto_open_package: config.auto_open_package(),
        efficiency,
        show_life: config.show_life(),
        auto_capture: config.auto_capture(),
        auto_open_treasure: config.auto_open_treasure(),
    }
}
