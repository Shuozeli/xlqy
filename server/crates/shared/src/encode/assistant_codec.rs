//! FlatBuffers encode/decode helpers for 仙侣助手 (assistant) configuration and statistics.

use super::enum_maps::*;
use flatbuffers::{FlatBufferBuilder, WIPOffset};

pub(super) fn stored_assistant_config_from_gen(
    config: assistant_gen::AssistantConfig<'_>,
) -> crate::models::StoredAssistantConfig {
    use crate::models::{
        BossKind, MonsterGrade, StoredAssistantActivityConfig, StoredAssistantActivityKind,
        StoredAssistantBossPolicy, StoredAssistantConfig, StoredAssistantSkillCondition,
        StoredAssistantSkillSlot, StoredAssistantTargetFilter, StoredAssistantTargetPreference,
    };

    let strings = |values: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>>| {
        values
            .map(|values| values.iter().map(str::to_string).collect())
            .unwrap_or_default()
    };
    let activities = config
        .activities()
        .map(|activities| {
            activities
                .iter()
                .map(|activity| {
                    let filter = activity.filter();
                    StoredAssistantActivityConfig {
                        kind: match activity.kind() {
                            assistant_gen::AssistantActivityKind::Pickup => {
                                StoredAssistantActivityKind::Pickup
                            }
                            assistant_gen::AssistantActivityKind::Skin => {
                                StoredAssistantActivityKind::Skin
                            }
                            assistant_gen::AssistantActivityKind::Gather => {
                                StoredAssistantActivityKind::Gather
                            }
                            assistant_gen::AssistantActivityKind::Mine => {
                                StoredAssistantActivityKind::Mine
                            }
                            _ => StoredAssistantActivityKind::Combat,
                        },
                        enabled: activity.enabled(),
                        filter: filter
                            .map(|filter| StoredAssistantTargetFilter {
                                name_filter_enabled: filter.name_filter_enabled(),
                                include_template_ids: strings(filter.include_template_ids()),
                                exclude_template_ids: strings(filter.exclude_template_ids()),
                                include_exact_names: strings(filter.include_exact_names()),
                                exclude_exact_names: strings(filter.exclude_exact_names()),
                                excluded_monster_grades: filter
                                    .excluded_monster_grades()
                                    .map(|values| {
                                        values
                                            .iter()
                                            .map(|value| MonsterGrade::from_u8(value.0))
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                                boss_policy: match filter.boss_policy() {
                                    assistant_gen::AssistantBossPolicy::ExcludeBosses => {
                                        StoredAssistantBossPolicy::ExcludeBosses
                                    }
                                    assistant_gen::AssistantBossPolicy::OnlyBosses => {
                                        StoredAssistantBossPolicy::OnlyBosses
                                    }
                                    _ => StoredAssistantBossPolicy::Any,
                                },
                                preferences: filter
                                    .preferences()
                                    .map(|preferences| {
                                        preferences
                                            .iter()
                                            .map(|preference| StoredAssistantTargetPreference {
                                                template_id: preference
                                                    .template_id()
                                                    .unwrap_or("")
                                                    .to_string(),
                                                exact_name: preference
                                                    .exact_name()
                                                    .unwrap_or("")
                                                    .to_string(),
                                                monster_grade: MonsterGrade::from_u8(
                                                    preference.monster_grade().0,
                                                ),
                                                boss_kind: BossKind::from_u8(
                                                    preference.boss_kind().0,
                                                ),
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
        flatbuffers::Vector<
            '_,
            flatbuffers::ForwardsUOffset<assistant_gen::AssistantSkillSlot<'_>>,
        >,
    >| {
        slots
            .map(|slots| {
                slots
                    .iter()
                    .map(|slot| {
                        let condition = slot.condition();
                        StoredAssistantSkillSlot {
                            disabled: slot.disabled(),
                            quick_slot: (slot.quick_slot() != 255).then_some(slot.quick_slot()),
                            skill_id: slot.skill_id().unwrap_or("").to_string(),
                            min_interval_ms: slot.min_interval_ms(),
                            condition: condition
                                .map(|condition| StoredAssistantSkillCondition {
                                    min_nearby_targets: condition.min_nearby_targets(),
                                    target_life_below_percent: condition
                                        .target_life_below_percent(),
                                    actor_life_above_percent: condition.actor_life_above_percent(),
                                    actor_mana_above_percent: condition.actor_mana_above_percent(),
                                    actor_thew_above_percent: condition.actor_thew_above_percent(),
                                    boss_only: condition.boss_only(),
                                    require_buff_absent: condition
                                        .require_buff_absent()
                                        .unwrap_or("")
                                        .to_string(),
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
            |efficiency| crate::models::StoredAssistantEfficiencyConfig {
                enabled: efficiency.enabled(),
                interval_seconds: efficiency.interval_seconds(),
            },
        )
        .unwrap_or_default();
    StoredAssistantConfig {
        activities,
        attack_skills: decode_slots(config.attack_skills()),
        support_skills: decode_slots(config.support_skills()),
        medicine: crate::assistant_medicine::codec::decode(config.medicine()),
        meditation: crate::assistant_meditation::codec::decode(config.meditation()),
        escape: crate::assistant_escape::codec::decode(config.escape()),
        auto_mount: config.auto_mount(),
        chat: crate::assistant_chat::codec::decode(config.chat()),
        auto_team: config.auto_team(),
        auto_repair: config.auto_repair(),
        auto_identify: config.auto_identify(),
        auto_open_package: config.auto_open_package(),
        efficiency,
        show_life: config.show_life(),
        auto_capture: config.auto_capture(),
        auto_open_treasure: config.auto_open_treasure(),
    }
}

pub(super) fn build_stored_assistant_config<'a>(
    fbb: &mut FlatBufferBuilder<'a>,
    config: &crate::models::StoredAssistantConfig,
) -> WIPOffset<assistant_gen::AssistantConfig<'a>> {
    use crate::models::StoredAssistantActivityKind;

    let mut activity_offsets = Vec::with_capacity(config.activities.len());
    for activity in &config.activities {
        let include_template_ids: Vec<_> = activity
            .filter
            .include_template_ids
            .iter()
            .map(|value| fbb.create_string(value))
            .collect();
        let include_template_ids = fbb.create_vector(&include_template_ids);
        let exclude_template_ids: Vec<_> = activity
            .filter
            .exclude_template_ids
            .iter()
            .map(|value| fbb.create_string(value))
            .collect();
        let exclude_template_ids = fbb.create_vector(&exclude_template_ids);
        let include_exact_names: Vec<_> = activity
            .filter
            .include_exact_names
            .iter()
            .map(|value| fbb.create_string(value))
            .collect();
        let include_exact_names = fbb.create_vector(&include_exact_names);
        let exclude_exact_names: Vec<_> = activity
            .filter
            .exclude_exact_names
            .iter()
            .map(|value| fbb.create_string(value))
            .collect();
        let exclude_exact_names = fbb.create_vector(&exclude_exact_names);
        let excluded_monster_grades: Vec<_> = activity
            .filter
            .excluded_monster_grades
            .iter()
            .map(|value| assistant_gen::MonsterGrade(*value as u8))
            .collect();
        let excluded_monster_grades = fbb.create_vector(&excluded_monster_grades);
        let mut preference_offsets = Vec::with_capacity(activity.filter.preferences.len());
        for preference in &activity.filter.preferences {
            let template_id = fbb.create_string(&preference.template_id);
            let exact_name = fbb.create_string(&preference.exact_name);
            preference_offsets.push(assistant_gen::AssistantTargetPreference::create(
                fbb,
                &assistant_gen::AssistantTargetPreferenceArgs {
                    template_id: Some(template_id),
                    exact_name: Some(exact_name),
                    monster_grade: assistant_gen::MonsterGrade(preference.monster_grade as u8),
                    boss_kind: assistant_gen::BossKind(preference.boss_kind as u8),
                    priority: preference.priority,
                },
            ));
        }
        let preferences = fbb.create_vector(&preference_offsets);
        let boss_policy = match activity.filter.boss_policy {
            crate::models::StoredAssistantBossPolicy::Any => {
                assistant_gen::AssistantBossPolicy::Any
            }
            crate::models::StoredAssistantBossPolicy::ExcludeBosses => {
                assistant_gen::AssistantBossPolicy::ExcludeBosses
            }
            crate::models::StoredAssistantBossPolicy::OnlyBosses => {
                assistant_gen::AssistantBossPolicy::OnlyBosses
            }
        };
        let filter = assistant_gen::AssistantTargetFilter::create(
            fbb,
            &assistant_gen::AssistantTargetFilterArgs {
                name_filter_enabled: activity.filter.name_filter_enabled,
                include_template_ids: Some(include_template_ids),
                exclude_template_ids: Some(exclude_template_ids),
                include_exact_names: Some(include_exact_names),
                exclude_exact_names: Some(exclude_exact_names),
                excluded_monster_grades: Some(excluded_monster_grades),
                boss_policy,
                preferences: Some(preferences),
            },
        );
        activity_offsets.push(assistant_gen::AssistantActivityConfig::create(
            fbb,
            &assistant_gen::AssistantActivityConfigArgs {
                kind: match activity.kind {
                    StoredAssistantActivityKind::Pickup => {
                        assistant_gen::AssistantActivityKind::Pickup
                    }
                    StoredAssistantActivityKind::Skin => assistant_gen::AssistantActivityKind::Skin,
                    StoredAssistantActivityKind::Gather => {
                        assistant_gen::AssistantActivityKind::Gather
                    }
                    StoredAssistantActivityKind::Mine => assistant_gen::AssistantActivityKind::Mine,
                    StoredAssistantActivityKind::Combat => {
                        assistant_gen::AssistantActivityKind::Combat
                    }
                },
                enabled: activity.enabled,
                filter: Some(filter),
            },
        ));
    }
    let activities = fbb.create_vector(&activity_offsets);

    let mut build_slots = |slots: &[crate::models::StoredAssistantSkillSlot]| {
        let mut offsets = Vec::with_capacity(slots.len());
        for slot in slots {
            let required_buff = fbb.create_string(&slot.condition.require_buff_absent);
            let condition = assistant_gen::AssistantSkillCondition::create(
                fbb,
                &assistant_gen::AssistantSkillConditionArgs {
                    min_nearby_targets: slot.condition.min_nearby_targets,
                    target_life_below_percent: slot.condition.target_life_below_percent,
                    actor_life_above_percent: slot.condition.actor_life_above_percent,
                    actor_mana_above_percent: slot.condition.actor_mana_above_percent,
                    actor_thew_above_percent: slot.condition.actor_thew_above_percent,
                    boss_only: slot.condition.boss_only,
                    require_buff_absent: Some(required_buff),
                },
            );
            let skill_id = fbb.create_string(&slot.skill_id);
            offsets.push(assistant_gen::AssistantSkillSlot::create(
                fbb,
                &assistant_gen::AssistantSkillSlotArgs {
                    disabled: slot.disabled,
                    quick_slot: slot.quick_slot.unwrap_or(255),
                    skill_id: Some(skill_id),
                    min_interval_ms: slot.min_interval_ms,
                    condition: Some(condition),
                },
            ));
        }
        fbb.create_vector(&offsets)
    };
    let attack_skills = build_slots(&config.attack_skills);
    let support_skills = build_slots(&config.support_skills);
    let medicine = crate::assistant_medicine::codec::encode(fbb, &config.medicine);
    let meditation = crate::assistant_meditation::codec::encode(fbb, &config.meditation);
    let escape = crate::assistant_escape::codec::encode(fbb, &config.escape);
    let chat = crate::assistant_chat::codec::encode(fbb, &config.chat);
    let efficiency = assistant_gen::AssistantEfficiencyConfig::create(
        fbb,
        &assistant_gen::AssistantEfficiencyConfigArgs {
            enabled: config.efficiency.enabled,
            interval_seconds: config.efficiency.interval_seconds,
        },
    );
    assistant_gen::AssistantConfig::create(
        fbb,
        &assistant_gen::AssistantConfigArgs {
            activities: Some(activities),
            attack_skills: Some(attack_skills),
            support_skills: Some(support_skills),
            medicine: Some(medicine),
            meditation: Some(meditation),
            escape: Some(escape),
            auto_mount: config.auto_mount,
            chat: Some(chat),
            auto_team: config.auto_team,
            auto_repair: config.auto_repair,
            auto_identify: config.auto_identify,
            auto_open_package: config.auto_open_package,
            efficiency: Some(efficiency),
            show_life: config.show_life,
            auto_capture: config.auto_capture,
            auto_open_treasure: config.auto_open_treasure,
        },
    )
}

pub(super) fn assistant_phase_to_gen(
    phase: crate::models::AssistantRuntimePhase,
) -> assistant_gen::AssistantPhase {
    use crate::models::AssistantRuntimePhase as Model;
    match phase {
        Model::Idle => assistant_gen::AssistantPhase::Idle,
        Model::Searching => assistant_gen::AssistantPhase::Searching,
        Model::Pursuing => assistant_gen::AssistantPhase::Pursuing,
        Model::Dismounting => assistant_gen::AssistantPhase::Dismounting,
        Model::SelectingSkill => assistant_gen::AssistantPhase::SelectingSkill,
        Model::AwaitingAction => assistant_gen::AssistantPhase::AwaitingAction,
        Model::PreparingCast => assistant_gen::AssistantPhase::PreparingCast,
        Model::Recovering => assistant_gen::AssistantPhase::Recovering,
        Model::Suspended => assistant_gen::AssistantPhase::Suspended,
        Model::Stopping => assistant_gen::AssistantPhase::Stopping,
        Model::Meditating => assistant_gen::AssistantPhase::Meditating,
        Model::Escaping => assistant_gen::AssistantPhase::Escaping,
        Model::Exchanging => assistant_gen::AssistantPhase::Exchanging,
    }
}

pub(crate) fn assistant_stop_reason_to_gen(
    reason: crate::models::AssistantRuntimeStopReason,
) -> assistant_gen::AssistantStopReason {
    use crate::models::AssistantRuntimeStopReason as Model;
    match reason {
        Model::None => assistant_gen::AssistantStopReason::None,
        Model::UserRequested => assistant_gen::AssistantStopReason::UserRequested,
        Model::ManualOverride => assistant_gen::AssistantStopReason::ManualOverride,
        Model::Dead => assistant_gen::AssistantStopReason::Dead,
        Model::MapChanged => assistant_gen::AssistantStopReason::MapChanged,
        Model::ExclusiveActivity => assistant_gen::AssistantStopReason::ExclusiveActivity,
        Model::NoControllerPresent => assistant_gen::AssistantStopReason::NoControllerPresent,
        Model::NoUsableSkill => assistant_gen::AssistantStopReason::NoUsableSkill,
        Model::ProtocolDesync => assistant_gen::AssistantStopReason::ProtocolDesync,
        Model::ServerRestart => assistant_gen::AssistantStopReason::ServerRestart,
    }
}

pub(super) fn assistant_control_result_to_gen(
    kind: crate::models::AssistantControlResultKind,
) -> assistant_gen::AssistantControlResultKind {
    use crate::models::AssistantControlResultKind as Model;
    match kind {
        Model::Accepted => assistant_gen::AssistantControlResultKind::Accepted,
        Model::StaleRevision => assistant_gen::AssistantControlResultKind::StaleRevision,
        Model::AlreadyRunning => assistant_gen::AssistantControlResultKind::AlreadyRunning,
        Model::NotRunning => assistant_gen::AssistantControlResultKind::NotRunning,
        Model::InvalidConfig => assistant_gen::AssistantControlResultKind::InvalidConfig,
        Model::CapabilityDenied => assistant_gen::AssistantControlResultKind::CapabilityDenied,
        Model::StaleRun => assistant_gen::AssistantControlResultKind::StaleRun,
    }
}

pub(super) fn build_assistant_amounts<'a>(
    fbb: &mut FlatBufferBuilder<'a>,
    amounts: &[crate::models::AssistantAmount],
) -> WIPOffset<
    flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<assistant_gen::AssistantAmount<'a>>>,
> {
    let mut offsets = Vec::with_capacity(amounts.len());
    for amount in amounts {
        let stable_id = fbb.create_string(&amount.stable_id);
        offsets.push(assistant_gen::AssistantAmount::create(
            fbb,
            &assistant_gen::AssistantAmountArgs {
                stable_id: Some(stable_id),
                amount: amount.amount,
            },
        ));
    }
    fbb.create_vector(&offsets)
}

pub(super) fn build_assistant_statistics<'a>(
    fbb: &mut FlatBufferBuilder<'a>,
    statistics: &crate::models::AssistantStatistics,
) -> WIPOffset<assistant_gen::AssistantStatisticsSnapshot<'a>> {
    let currencies = build_assistant_amounts(fbb, &statistics.currencies);
    let items_gained = build_assistant_amounts(fbb, &statistics.items_gained);
    let items_consumed = build_assistant_amounts(fbb, &statistics.items_consumed);
    let named_items =
        crate::assistant_statistics::codec::encode_names(fbb, &statistics.named_items);
    let named_kills =
        crate::assistant_statistics::codec::encode_names(fbb, &statistics.named_kills);
    let named_uses = crate::assistant_statistics::codec::encode_names(fbb, &statistics.named_uses);
    let failures: Vec<WIPOffset<assistant_gen::AssistantFailureCount<'a>>> = Vec::new();
    let failures = fbb.create_vector(&failures);
    assistant_gen::AssistantStatisticsSnapshot::create(
        fbb,
        &assistant_gen::AssistantStatisticsSnapshotArgs {
            sequence: statistics.sequence,
            running_ms: statistics.running_ms,
            combat_ms: statistics.combat_ms,
            suspended_ms: statistics.suspended_ms,
            kills: statistics.kills,
            deaths: statistics.deaths,
            experience: statistics.experience,
            currencies: Some(currencies),
            items_gained: Some(items_gained),
            items_consumed: Some(items_consumed),
            failures: Some(failures),
            numen: statistics.numen,
            pickup_attempts: statistics.pickup_attempts,
            gather_attempts: statistics.gather_attempts,
            mining_attempts: statistics.mining_attempts,
            skinning_attempts: statistics.skinning_attempts,
            named_items: Some(named_items),
            named_kills: Some(named_kills),
            named_uses: Some(named_uses),
        },
    )
}

pub(super) fn assistant_phase_from_gen(
    phase: assistant_gen::AssistantPhase,
) -> crate::models::AssistantRuntimePhase {
    use crate::models::AssistantRuntimePhase as Model;
    match phase {
        assistant_gen::AssistantPhase::Searching => Model::Searching,
        assistant_gen::AssistantPhase::Pursuing => Model::Pursuing,
        assistant_gen::AssistantPhase::Dismounting => Model::Dismounting,
        assistant_gen::AssistantPhase::SelectingSkill => Model::SelectingSkill,
        assistant_gen::AssistantPhase::AwaitingAction => Model::AwaitingAction,
        assistant_gen::AssistantPhase::PreparingCast => Model::PreparingCast,
        assistant_gen::AssistantPhase::Recovering => Model::Recovering,
        assistant_gen::AssistantPhase::Suspended => Model::Suspended,
        assistant_gen::AssistantPhase::Stopping => Model::Stopping,
        assistant_gen::AssistantPhase::Meditating => Model::Meditating,
        assistant_gen::AssistantPhase::Escaping => Model::Escaping,
        assistant_gen::AssistantPhase::Exchanging => Model::Exchanging,
        _ => Model::Idle,
    }
}

pub(super) fn assistant_stop_reason_from_gen(
    reason: assistant_gen::AssistantStopReason,
) -> crate::models::AssistantRuntimeStopReason {
    use crate::models::AssistantRuntimeStopReason as Model;
    match reason {
        assistant_gen::AssistantStopReason::UserRequested => Model::UserRequested,
        assistant_gen::AssistantStopReason::ManualOverride => Model::ManualOverride,
        assistant_gen::AssistantStopReason::Dead => Model::Dead,
        assistant_gen::AssistantStopReason::MapChanged => Model::MapChanged,
        assistant_gen::AssistantStopReason::ExclusiveActivity => Model::ExclusiveActivity,
        assistant_gen::AssistantStopReason::NoControllerPresent => Model::NoControllerPresent,
        assistant_gen::AssistantStopReason::NoUsableSkill => Model::NoUsableSkill,
        assistant_gen::AssistantStopReason::ProtocolDesync => Model::ProtocolDesync,
        assistant_gen::AssistantStopReason::ServerRestart => Model::ServerRestart,
        _ => Model::None,
    }
}

pub(super) fn assistant_control_result_from_gen(
    kind: assistant_gen::AssistantControlResultKind,
) -> crate::models::AssistantControlResultKind {
    use crate::models::AssistantControlResultKind as Model;
    match kind {
        assistant_gen::AssistantControlResultKind::StaleRevision => Model::StaleRevision,
        assistant_gen::AssistantControlResultKind::AlreadyRunning => Model::AlreadyRunning,
        assistant_gen::AssistantControlResultKind::NotRunning => Model::NotRunning,
        assistant_gen::AssistantControlResultKind::InvalidConfig => Model::InvalidConfig,
        assistant_gen::AssistantControlResultKind::CapabilityDenied => Model::CapabilityDenied,
        assistant_gen::AssistantControlResultKind::StaleRun => Model::StaleRun,
        _ => Model::Accepted,
    }
}

pub(super) fn assistant_statistics_from_gen(
    statistics: assistant_gen::AssistantStatisticsSnapshot<'_>,
) -> crate::models::AssistantStatistics {
    let amounts = |values: Option<
        flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<assistant_gen::AssistantAmount<'_>>>,
    >| {
        values
            .map(|values| {
                values
                    .iter()
                    .map(|value| crate::models::AssistantAmount {
                        stable_id: value.stable_id().unwrap_or("").to_string(),
                        amount: value.amount(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    crate::models::AssistantStatistics {
        sequence: statistics.sequence(),
        running_ms: statistics.running_ms(),
        combat_ms: statistics.combat_ms(),
        suspended_ms: statistics.suspended_ms(),
        kills: statistics.kills(),
        deaths: statistics.deaths(),
        experience: statistics.experience(),
        currencies: amounts(statistics.currencies()),
        items_gained: amounts(statistics.items_gained()),
        items_consumed: amounts(statistics.items_consumed()),
        numen: statistics.numen(),
        pickup_attempts: statistics.pickup_attempts(),
        gather_attempts: statistics.gather_attempts(),
        mining_attempts: statistics.mining_attempts(),
        skinning_attempts: statistics.skinning_attempts(),
        named_items: crate::assistant_statistics::codec::decode_names(statistics.named_items()),
        named_kills: crate::assistant_statistics::codec::decode_names(statistics.named_kills()),
        named_uses: crate::assistant_statistics::codec::decode_names(statistics.named_uses()),
    }
}
