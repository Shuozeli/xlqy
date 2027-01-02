use super::assistant_state::{AssistantConfigState, AssistantSkillSlotState};
use super::c2s_basic::finish_c2s;
use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::FlatBufferBuilder;

pub(super) fn assistant_string_vector<'a>(
    b: &mut FlatBufferBuilder<'a>,
    values: &[String],
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>> {
    let values = values
        .iter()
        .map(|value| b.create_string(value))
        .collect::<Vec<_>>();
    b.create_vector(&values)
}

pub(super) fn build_assistant_config<'a>(
    b: &mut FlatBufferBuilder<'a>,
    config: &AssistantConfigState,
) -> flatbuffers::WIPOffset<p::AssistantConfig<'a>> {
    let mut activities = Vec::with_capacity(config.activities.len());
    for activity in &config.activities {
        let include_template_ids =
            assistant_string_vector(b, &activity.filter.include_template_ids);
        let exclude_template_ids =
            assistant_string_vector(b, &activity.filter.exclude_template_ids);
        let include_exact_names = assistant_string_vector(b, &activity.filter.include_exact_names);
        let exclude_exact_names = assistant_string_vector(b, &activity.filter.exclude_exact_names);
        let excluded_monster_grades = activity
            .filter
            .excluded_monster_grades
            .iter()
            .map(|value| p::MonsterGrade(*value))
            .collect::<Vec<_>>();
        let excluded_monster_grades = b.create_vector(&excluded_monster_grades);
        let mut preference_offsets = Vec::with_capacity(activity.filter.preferences.len());
        for preference in &activity.filter.preferences {
            let template_id = b.create_string(&preference.template_id);
            let exact_name = b.create_string(&preference.exact_name);
            preference_offsets.push(p::AssistantTargetPreference::create(
                b,
                &p::AssistantTargetPreferenceArgs {
                    template_id: Some(template_id),
                    exact_name: Some(exact_name),
                    monster_grade: p::MonsterGrade(preference.monster_grade),
                    boss_kind: p::BossKind(preference.boss_kind),
                    priority: preference.priority,
                },
            ));
        }
        let preferences = b.create_vector(&preference_offsets);
        let filter = p::AssistantTargetFilter::create(
            b,
            &p::AssistantTargetFilterArgs {
                name_filter_enabled: activity.filter.name_filter_enabled,
                include_template_ids: Some(include_template_ids),
                exclude_template_ids: Some(exclude_template_ids),
                include_exact_names: Some(include_exact_names),
                exclude_exact_names: Some(exclude_exact_names),
                excluded_monster_grades: Some(excluded_monster_grades),
                boss_policy: p::AssistantBossPolicy(activity.filter.boss_policy),
                preferences: Some(preferences),
            },
        );
        activities.push(p::AssistantActivityConfig::create(
            b,
            &p::AssistantActivityConfigArgs {
                kind: p::AssistantActivityKind(activity.kind),
                enabled: activity.enabled,
                filter: Some(filter),
            },
        ));
    }
    let activities = b.create_vector(&activities);
    let mut build_skill_slots = |slots: &[AssistantSkillSlotState]| {
        let mut offsets = Vec::with_capacity(slots.len());
        for slot in slots {
            let skill_id = b.create_string(&slot.skill_id);
            let require_buff_absent = b.create_string(&slot.condition.require_buff_absent);
            let condition = p::AssistantSkillCondition::create(
                b,
                &p::AssistantSkillConditionArgs {
                    min_nearby_targets: slot.condition.min_nearby_targets,
                    target_life_below_percent: slot.condition.target_life_below_percent,
                    actor_life_above_percent: slot.condition.actor_life_above_percent,
                    actor_mana_above_percent: slot.condition.actor_mana_above_percent,
                    actor_thew_above_percent: slot.condition.actor_thew_above_percent,
                    boss_only: slot.condition.boss_only,
                    require_buff_absent: Some(require_buff_absent),
                },
            );
            offsets.push(p::AssistantSkillSlot::create(
                b,
                &p::AssistantSkillSlotArgs {
                    disabled: slot.disabled,
                    quick_slot: slot.quick_slot.unwrap_or(255),
                    skill_id: Some(skill_id),
                    min_interval_ms: slot.min_interval_ms,
                    condition: Some(condition),
                },
            ));
        }
        b.create_vector(&offsets)
    };
    let attack_skills = build_skill_slots(&config.attack_skills);
    let support_skills = build_skill_slots(&config.support_skills);
    let medicine = crate::assistant_medicine::encode(b, &config.medicine);
    let meditation = crate::assistant_meditation::encode(b, &config.meditation);
    let escape = crate::assistant_escape::encode(b, &config.escape);
    let chat = crate::assistant_chat::encode(b, &config.chat);
    let efficiency = p::AssistantEfficiencyConfig::create(
        b,
        &p::AssistantEfficiencyConfigArgs {
            enabled: config.efficiency.enabled,
            interval_seconds: config.efficiency.interval_seconds,
        },
    );
    p::AssistantConfig::create(
        b,
        &p::AssistantConfigArgs {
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
            auto_open_package: config.auto_open_package,
            efficiency: Some(efficiency),
            show_life: config.show_life,
            auto_capture: config.auto_capture,
            auto_open_treasure: config.auto_open_treasure,
            // `auto_identify` has no effect since 2026-12-26.
            ..Default::default()
        },
    )
}

pub fn encode_trade_action(intent: xlqy_core::TradeIntent) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let empty_target = b.create_string("");
    let empty_partner = b.create_string("");
    let (command, bag_slot, offer_slot, gold) = match intent {
        xlqy_core::TradeIntent::Lock => (p::TradeCommand::Lock, 0, 0, 0),
        xlqy_core::TradeIntent::Unlock => (p::TradeCommand::Unlock, 0, 0, 0),
        xlqy_core::TradeIntent::Confirm => (p::TradeCommand::Confirm, 0, 0, 0),
        xlqy_core::TradeIntent::Cancel => (p::TradeCommand::Cancel, 0, 0, 0),
        xlqy_core::TradeIntent::AddItem {
            bag_slot,
            offer_slot,
        } => (p::TradeCommand::AddItem, bag_slot, offer_slot, 0),
        xlqy_core::TradeIntent::RemoveItem { offer_slot } => {
            (p::TradeCommand::RemoveItem, 0, offer_slot, 0)
        }
        xlqy_core::TradeIntent::SetGold { gold } => (p::TradeCommand::SetGold, 0, 0, gold),
    };
    let message = p::C2sTradeCommand::create(
        &mut b,
        &p::C2sTradeCommandArgs {
            command,
            target_id: Some(empty_target),
            partner_name: Some(empty_partner),
            bag_slot,
            offer_slot,
            gold,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sTradeCommand, message.as_union_value())
}

pub(super) fn encode_trade_command(command: p::TradeCommand, target_id: &str, partner_name: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let target_id = b.create_string(target_id);
    let partner_name = b.create_string(partner_name);
    let message = p::C2sTradeCommand::create(
        &mut b,
        &p::C2sTradeCommandArgs {
            command,
            target_id: Some(target_id),
            partner_name: Some(partner_name),
            bag_slot: 0,
            offer_slot: 0,
            gold: 0,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sTradeCommand, message.as_union_value())
}

pub fn encode_trade_request(target_id: &str) -> Vec<u8> {
    encode_trade_command(p::TradeCommand::Request, target_id, "")
}

pub fn encode_trade_invitation_decision(partner_name: &str, accept: bool) -> Vec<u8> {
    encode_trade_command(
        if accept {
            p::TradeCommand::Accept
        } else {
            p::TradeCommand::Decline
        },
        "",
        partner_name,
    )
}

pub fn encode_team_command(command: &xlqy_app::TeamCommand) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    match command {
        xlqy_app::TeamCommand::Invite { target } => {
            let target = b.create_string(target);
            let message = p::C2sTeamInvite::create(
                &mut b,
                &p::C2sTeamInviteArgs {
                    target: Some(target),
                },
            );
            finish_c2s(b, p::AnyC2s::C2sTeamInvite, message.as_union_value())
        }
        xlqy_app::TeamCommand::Accept { leader } => {
            let leader = b.create_string(leader);
            let message = p::C2sTeamAccept::create(
                &mut b,
                &p::C2sTeamAcceptArgs {
                    leader: Some(leader),
                },
            );
            finish_c2s(b, p::AnyC2s::C2sTeamAccept, message.as_union_value())
        }
        xlqy_app::TeamCommand::Leave => {
            let message = p::C2sTeamLeave::create(&mut b, &p::C2sTeamLeaveArgs {});
            finish_c2s(b, p::AnyC2s::C2sTeamLeave, message.as_union_value())
        }
        xlqy_app::TeamCommand::Kick { target } => {
            let target = b.create_string(target);
            let message = p::C2sTeamKick::create(
                &mut b,
                &p::C2sTeamKickArgs {
                    target: Some(target),
                },
            );
            finish_c2s(b, p::AnyC2s::C2sTeamKick, message.as_union_value())
        }
        xlqy_app::TeamCommand::Create
        | xlqy_app::TeamCommand::Reject { .. }
        | xlqy_app::TeamCommand::Apply { .. }
        | xlqy_app::TeamCommand::AcceptApplication { .. }
        | xlqy_app::TeamCommand::RejectApplication { .. }
        | xlqy_app::TeamCommand::TransferLeader { .. }
        | xlqy_app::TeamCommand::SetExpMode { .. }
        | xlqy_app::TeamCommand::SetItemMode { .. }
        | xlqy_app::TeamCommand::InspectAttributes { .. }
        | xlqy_app::TeamCommand::InspectCoordinates { .. }
        | xlqy_app::TeamCommand::InspectEquipment { .. } => {
            let (kind, target, mode) = match command {
                xlqy_app::TeamCommand::Create => (p::TeamControlKind::Create, "", 0),
                xlqy_app::TeamCommand::Reject { leader } => {
                    (p::TeamControlKind::RejectInvite, leader.as_str(), 0)
                }
                xlqy_app::TeamCommand::Apply { leader } => {
                    (p::TeamControlKind::Apply, leader.as_str(), 0)
                }
                xlqy_app::TeamCommand::AcceptApplication { applicant } => {
                    (p::TeamControlKind::AcceptApplication, applicant.as_str(), 0)
                }
                xlqy_app::TeamCommand::RejectApplication { applicant } => {
                    (p::TeamControlKind::RejectApplication, applicant.as_str(), 0)
                }
                xlqy_app::TeamCommand::TransferLeader { target } => {
                    (p::TeamControlKind::TransferLeader, target.as_str(), 0)
                }
                xlqy_app::TeamCommand::SetExpMode { mode } => {
                    (p::TeamControlKind::SetExpMode, "", *mode)
                }
                xlqy_app::TeamCommand::SetItemMode { mode } => {
                    (p::TeamControlKind::SetItemMode, "", *mode)
                }
                xlqy_app::TeamCommand::InspectAttributes { target } => {
                    (p::TeamControlKind::InspectAttributes, target.as_str(), 0)
                }
                xlqy_app::TeamCommand::InspectCoordinates { target } => {
                    (p::TeamControlKind::InspectCoordinates, target.as_str(), 0)
                }
                xlqy_app::TeamCommand::InspectEquipment { target } => {
                    (p::TeamControlKind::InspectEquipment, target.as_str(), 0)
                }
                _ => unreachable!(),
            };
            let target = b.create_string(target);
            let message = p::C2sTeamControl::create(
                &mut b,
                &p::C2sTeamControlArgs {
                    kind,
                    target: Some(target),
                    mode,
                },
            );
            finish_c2s(b, p::AnyC2s::C2sTeamControl, message.as_union_value())
        }
    }
}

pub fn encode_friend_add(name: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string(name);
    let message = p::C2sFriendAdd::create(&mut b, &p::C2sFriendAddArgs { name: Some(name) });
    finish_c2s(b, p::AnyC2s::C2sFriendAdd, message.as_union_value())
}

pub fn encode_friend_remove(name: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string(name);
    let message = p::C2sFriendRemove::create(&mut b, &p::C2sFriendRemoveArgs { name: Some(name) });
    finish_c2s(b, p::AnyC2s::C2sFriendRemove, message.as_union_value())
}

pub fn encode_friend_inspect(name: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string(name);
    let message =
        p::C2sFriendInspect::create(&mut b, &p::C2sFriendInspectArgs { name: Some(name) });
    finish_c2s(b, p::AnyC2s::C2sFriendInspect, message.as_union_value())
}

pub fn encode_friend_decision(requester: &str, accept: bool) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let requester = b.create_string(requester);
    let message = p::C2sFriendDecision::create(
        &mut b,
        &p::C2sFriendDecisionArgs {
            requester: Some(requester),
            accept,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sFriendDecision, message.as_union_value())
}

pub fn encode_friend_relation_set(
    name: &str,
    kind: xlqy_app::FriendRelationKind,
    present: bool,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string(name);
    let message = p::C2sFriendRelationSet::create(
        &mut b,
        &p::C2sFriendRelationSetArgs {
            name: Some(name),
            kind: match kind {
                xlqy_app::FriendRelationKind::Enemy => p::FriendRelationKind::Enemy,
                xlqy_app::FriendRelationKind::Blocked => p::FriendRelationKind::Blocked,
            },
            present,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sFriendRelationSet, message.as_union_value())
}
