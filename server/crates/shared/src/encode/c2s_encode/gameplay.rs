//! Session, movement, combat, assistant, dialogue, task, and character C2S encoders.

use super::super::assistant_codec::*;
use super::super::enum_maps::*;
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

pub(super) fn build_c2s<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    msg: &C2sMsg,
    catalogue_hash: u64,
) -> (AnyC2s, WIPOffset<UnionWIPOffset>) {
    match msg {
        C2sMsg::Login {
            account,
            password,
            version,
            client_kind,
            locale,
        } => {
            let a = fbb.create_string(account);
            let p = fbb.create_string(password);
            let inner = C2sLogin::create(
                fbb,
                &C2sLoginArgs {
                    inventory_deltas: false,
                    account: Some(a),
                    password: Some(p),
                    version: *version,
                    client_kind: assistant_gen::ClientKind(*client_kind as u8),
                    locale: assistant_gen::Locale(locale.0),
                    catalogue_hash,
                },
            );
            (AnyC2s::C2sLogin, inner.as_union_value())
        }
        C2sMsg::Register {
            account,
            password,
            version,
            client_kind,
            locale,
        } => {
            let a = fbb.create_string(account);
            let p = fbb.create_string(password);
            let inner = C2sRegister::create(
                fbb,
                &C2sRegisterArgs {
                    inventory_deltas: false,
                    account: Some(a),
                    password: Some(p),
                    version: *version,
                    client_kind: assistant_gen::ClientKind(*client_kind as u8),
                    locale: assistant_gen::Locale(locale.0),
                    catalogue_hash,
                },
            );
            (AnyC2s::C2sRegister, inner.as_union_value())
        }
        C2sMsg::SelectChar { name } => {
            let n = fbb.create_string(name);
            let inner = C2sSelectChar::create(fbb, &C2sSelectCharArgs { name: Some(n) });
            (AnyC2s::C2sSelectChar, inner.as_union_value())
        }
        C2sMsg::MapRequest { request_id, map } => {
            let map = fbb.create_string(map);
            let inner = assistant_gen::C2sMapRequest::create(
                fbb,
                &assistant_gen::C2sMapRequestArgs {
                    request_id: *request_id,
                    map: Some(map),
                },
            );
            (AnyC2s::C2sMapRequest, inner.as_union_value())
        }
        C2sMsg::PathRequest {
            request_id,
            map,
            start_x,
            start_y,
            end_x,
            end_y,
            mounted,
            strict_source,
        } => {
            let map = fbb.create_string(map);
            let start = assistant_gen::MapCoord::new(i32::from(*start_x), i32::from(*start_y));
            let end = assistant_gen::MapCoord::new(i32::from(*end_x), i32::from(*end_y));
            let inner = assistant_gen::C2sPathRequest::create(
                fbb,
                &assistant_gen::C2sPathRequestArgs {
                    request_id: *request_id,
                    map: Some(map),
                    start: Some(&start),
                    end: Some(&end),
                    mounted: *mounted,
                    strict_source: *strict_source,
                },
            );
            (AnyC2s::C2sPathRequest, inner.as_union_value())
        }
        C2sMsg::Move { dest_x, dest_y } => {
            let inner = C2sMove::create(
                fbb,
                &C2sMoveArgs {
                    dest_x: *dest_x,
                    dest_y: *dest_y,
                },
            );
            (AnyC2s::C2sMove, inner.as_union_value())
        }
        C2sMsg::MoveCommand { command } => {
            let map_id = fbb.create_string(&command.map_id);
            let from = build_move_point(fbb, command.from);
            let to = build_move_point(fbb, command.to);
            let inner = C2sMoveCommand::create(
                fbb,
                &C2sMoveCommandArgs {
                    client_move_seq: command.client_move_seq,
                    client_time_ms: command.client_time_ms,
                    map_id: Some(map_id),
                    kind: move_command_kind_to_gen(command.kind),
                    input: move_input_kind_to_gen(command.input),
                    from: Some(from),
                    to: Some(to),
                    speed: command.speed,
                    direction: command.direction,
                    mounted: command.mounted,
                },
            );
            (AnyC2s::C2sMoveCommand, inner.as_union_value())
        }
        C2sMsg::Run {
            x,
            y,
            dest_x,
            dest_y,
            speed,
        } => {
            let inner = C2sRun::create(
                fbb,
                &C2sRunArgs {
                    x: *x,
                    y: *y,
                    dest_x: *dest_x,
                    dest_y: *dest_y,
                    speed: *speed,
                },
            );
            (AnyC2s::C2sRun, inner.as_union_value())
        }
        C2sMsg::Stand {
            x,
            y,
            direction,
            appearance_action,
            contact_name,
        } => {
            let contact_name = fbb.create_string(contact_name);
            let inner = C2sStand::create(
                fbb,
                &C2sStandArgs {
                    x: *x,
                    y: *y,
                    direction: *direction,
                    appearance_action: *appearance_action,
                    contact_name: Some(contact_name),
                },
            );
            (AnyC2s::C2sStand, inner.as_union_value())
        }
        C2sMsg::Sit => {
            let inner = C2sSit::create(fbb, &C2sSitArgs {});
            (AnyC2s::C2sSit, inner.as_union_value())
        }
        C2sMsg::SetMount { mounted } => {
            let inner = C2sSetMount::create(fbb, &C2sSetMountArgs { mounted: *mounted });
            (AnyC2s::C2sSetMount, inner.as_union_value())
        }
        C2sMsg::CompanionAttack { .. }
        | C2sMsg::CompanionMove { .. }
        | C2sMsg::CombatObject { .. } => crate::companion_commands::encode(fbb, msg),
        C2sMsg::EquipmentUpgrade { .. } => crate::equipment_upgrade::encode_c2s(fbb, msg),
        C2sMsg::EquipmentRefine { action, lock_mask } => {
            crate::equipment_refine::encode_c2s(fbb, *action, *lock_mask)
        }
        C2sMsg::EquipmentInlay { action, stat } => {
            crate::equipment_inlay::encode_c2s(fbb, *action, *stat)
        }
        C2sMsg::EquipmentRecycle {
            action,
            class_mask,
            auto,
        } => crate::equipment_recycle::encode_c2s(fbb, *action, *class_mask, *auto),
        C2sMsg::Ping { nonce } => crate::latency::encode_c2s(fbb, *nonce),
        C2sMsg::Resume {
            token,
            version,
            client_kind,
            locale,
        } => crate::resume::encode_c2s(fbb, token, *version, *client_kind, *locale, catalogue_hash),
        C2sMsg::RevokeResume { token } => crate::resume::encode_revoke(fbb, token),
        C2sMsg::PlayerLogRequest {
            before_seq,
            limit,
            category,
        } => crate::player_log::codec::encode_c2s(fbb, *before_seq, *limit, *category),
        C2sMsg::WelfareRequest { action, tier, key } => {
            crate::welfare::codec::encode_c2s(fbb, *action, *tier, key)
        }
        C2sMsg::AfkRequest { request } => crate::afk::codec::encode_c2s(fbb, request),
        C2sMsg::MailboxRequest { action, mail_id } => {
            crate::mailbox::codec::encode_c2s(fbb, *action, *mail_id)
        }
        C2sMsg::Feedback { text, details } => crate::feedback::encode_c2s(fbb, text, details),
        C2sMsg::V3Action {
            action,
            param_str,
            param_u64,
            min_tier,
            min_affixes,
            min_gold_affixes,
            filter,
        } => crate::v3::codec::encode_c2s(
            fbb,
            *action,
            param_str,
            *param_u64,
            *min_tier,
            *min_affixes,
            *min_gold_affixes,
            *filter,
        ),
        C2sMsg::SetLocale { locale } => {
            let inner = assistant_gen::C2sSetLocale::create(
                fbb,
                &assistant_gen::C2sSetLocaleArgs {
                    locale: assistant_gen::Locale(locale.0),
                    catalogue_hash,
                },
            );
            (AnyC2s::C2sSetLocale, inner.as_union_value())
        }
        C2sMsg::Jump {
            x,
            y,
            dest_x,
            dest_y,
        } => crate::jump::encode_c2s(fbb, (*x, *y), (*dest_x, *dest_y)),
        C2sMsg::Attack { target_id } => {
            let tid = fbb.create_string(target_id);
            let inner = C2sAttack::create(
                fbb,
                &C2sAttackArgs {
                    target_id: Some(tid),
                    ..Default::default()
                },
            );
            (AnyC2s::C2sAttack, inner.as_union_value())
        }
        C2sMsg::ForcedAttack { x, y } => {
            let inner = C2sAttack::create(
                fbb,
                &C2sAttackArgs {
                    target_id: None,
                    forced: true,
                    dest_x: *x,
                    dest_y: *y,
                },
            );
            (AnyC2s::C2sAttack, inner.as_union_value())
        }
        C2sMsg::DebugActorBars {
            template_id,
            pet_combat,
            lethal_preview,
            engage_existing_actor,
            expected_actor_id,
            expected_actor_x,
            expected_actor_y,
        } => {
            let template_id = fbb.create_string(template_id);
            let expected_actor_id = fbb.create_string(expected_actor_id);
            let inner = C2sDebugActorBars::create(
                fbb,
                &C2sDebugActorBarsArgs {
                    template_id: Some(template_id),
                    pet_combat: *pet_combat,
                    lethal_preview: *lethal_preview,
                    engage_existing_actor: *engage_existing_actor,
                    expected_actor_id: Some(expected_actor_id),
                    expected_actor_x: *expected_actor_x,
                    expected_actor_y: *expected_actor_y,
                },
            );
            (AnyC2s::C2sDebugActorBars, inner.as_union_value())
        }
        C2sMsg::DebugSkillFixture {
            skill_id,
            level,
            player_dead,
            player_level,
            learned,
        } => {
            let skill_id = fbb.create_string(skill_id);
            let inner = C2sDebugSkillFixture::create(
                fbb,
                &C2sDebugSkillFixtureArgs {
                    skill_id: Some(skill_id),
                    level: *level,
                    player_dead: *player_dead,
                    player_level: *player_level,
                    learned: *learned,
                },
            );
            (AnyC2s::C2sDebugSkillFixture, inner.as_union_value())
        }
        C2sMsg::AssistantSnapshotRequest { client_request_id } => {
            let inner = assistant_gen::C2sAssistantSnapshotRequest::create(
                fbb,
                &assistant_gen::C2sAssistantSnapshotRequestArgs {
                    client_request_id: *client_request_id,
                },
            );
            (
                AnyC2s::C2sAssistantSnapshotRequest,
                inner.as_union_value(),
            )
        }
        C2sMsg::AssistantStatisticsRefresh {
            client_request_id,
            run_id,
            expected_runtime_revision,
        } => {
            let inner = assistant_gen::C2sAssistantStatisticsRefresh::create(
                fbb,
                &assistant_gen::C2sAssistantStatisticsRefreshArgs {
                    client_request_id: *client_request_id,
                    run_id: *run_id,
                    expected_runtime_revision: *expected_runtime_revision,
                },
            );
            (
                AnyC2s::C2sAssistantStatisticsRefresh,
                inner.as_union_value(),
            )
        }
        C2sMsg::AssistantStatisticsClear {
            client_request_id,
            run_id,
            expected_runtime_revision,
            expected_statistics_sequence,
        } => {
            let inner = assistant_gen::C2sAssistantStatisticsClear::create(
                fbb,
                &assistant_gen::C2sAssistantStatisticsClearArgs {
                    client_request_id: *client_request_id,
                    run_id: *run_id,
                    expected_runtime_revision: *expected_runtime_revision,
                    expected_statistics_sequence: *expected_statistics_sequence,
                },
            );
            (AnyC2s::C2sAssistantStatisticsClear, inner.as_union_value())
        }
        C2sMsg::AssistantStatisticsImport {
            client_request_id,
            run_id,
            expected_runtime_revision,
            expected_statistics_sequence,
            statistics,
        } => {
            let statistics = build_assistant_statistics(fbb, statistics);
            let inner = assistant_gen::C2sAssistantStatisticsImport::create(
                fbb,
                &assistant_gen::C2sAssistantStatisticsImportArgs {
                    client_request_id: *client_request_id,
                    run_id: *run_id,
                    expected_runtime_revision: *expected_runtime_revision,
                    expected_statistics_sequence: *expected_statistics_sequence,
                    statistics: Some(statistics),
                },
            );
            (AnyC2s::C2sAssistantStatisticsImport, inner.as_union_value())
        }
        C2sMsg::AssistantStart {
            client_request_id,
            expected_runtime_revision,
            expected_config_revision,
        } => {
            let inner = assistant_gen::C2sAssistantStart::create(
                fbb,
                &assistant_gen::C2sAssistantStartArgs {
                    client_request_id: *client_request_id,
                    expected_runtime_revision: *expected_runtime_revision,
                    expected_config_revision: *expected_config_revision,
                },
            );
            (AnyC2s::C2sAssistantStart, inner.as_union_value())
        }
        C2sMsg::AssistantStop {
            client_request_id,
            run_id,
            expected_runtime_revision,
        } => {
            let inner = assistant_gen::C2sAssistantStop::create(
                fbb,
                &assistant_gen::C2sAssistantStopArgs {
                    client_request_id: *client_request_id,
                    run_id: *run_id,
                    expected_runtime_revision: *expected_runtime_revision,
                },
            );
            (AnyC2s::C2sAssistantStop, inner.as_union_value())
        }
        C2sMsg::AssistantUpdateConfig {
            client_request_id,
            run_id,
            expected_runtime_revision,
            expected_config_revision,
            config_version,
            config,
        } => {
            let config = build_stored_assistant_config(fbb, config);
            let inner = assistant_gen::C2sAssistantUpdateConfig::create(
                fbb,
                &assistant_gen::C2sAssistantUpdateConfigArgs {
                    client_request_id: *client_request_id,
                    run_id: *run_id,
                    expected_runtime_revision: *expected_runtime_revision,
                    expected_config_revision: *expected_config_revision,
                    config_version: *config_version,
                    config: Some(config),
                },
            );
            (AnyC2s::C2sAssistantUpdateConfig, inner.as_union_value())
        }
        C2sMsg::AssistantExchange { kind, running } => {
            let kind = match kind {
                AssistantExchangeKind::ImmortalDew => {
                    assistant_gen::AssistantExchangeKind::ImmortalDew
                }
                AssistantExchangeKind::DemonSoul => assistant_gen::AssistantExchangeKind::DemonSoul,
                AssistantExchangeKind::TrialStone => {
                    assistant_gen::AssistantExchangeKind::TrialStone
                }
            };
            let inner = assistant_gen::C2sAssistantExchange::create(
                fbb,
                &assistant_gen::C2sAssistantExchangeArgs {
                    kind,
                    running: *running,
                },
            );
            (AnyC2s::C2sAssistantExchange, inner.as_union_value())
        }
        C2sMsg::TalkToNpc { npc_id } => {
            let nid = fbb.create_string(npc_id);
            let inner = C2sTalkToNpc::create(fbb, &C2sTalkToNpcArgs { npc_id: Some(nid) });
            (AnyC2s::C2sTalkToNpc, inner.as_union_value())
        }
        C2sMsg::ResourceAction {
            npc_id,
            interaction,
        } => {
            let npc_id = fbb.create_string(npc_id);
            let inner = C2sResourceAction::create(
                fbb,
                &C2sResourceActionArgs {
                    npc_id: Some(npc_id),
                    interaction: GenEntityInteraction(*interaction as u8),
                },
            );
            (AnyC2s::C2sResourceAction, inner.as_union_value())
        }
        C2sMsg::QuestAction {
            npc_id,
            quest_name,
            action,
        } => {
            let npc_id = fbb.create_string(npc_id);
            let quest_name = fbb.create_string(quest_name);
            let action = fbb.create_string(action);
            let inner = C2sQuestAction::create(
                fbb,
                &C2sQuestActionArgs {
                    npc_id: Some(npc_id),
                    quest_name: Some(quest_name),
                    action: Some(action),
                },
            );
            (AnyC2s::C2sQuestAction, inner.as_union_value())
        }
        C2sMsg::DialogueResponse {
            interaction_id,
            node_id,
            kind,
            choice_id,
            input_value,
        } => {
            let interaction_id = fbb.create_string(interaction_id);
            let node_id = fbb.create_string(node_id);
            let choice_id = fbb.create_string(choice_id);
            let input_value = fbb.create_string(input_value);
            let inner = C2sDialogueResponse::create(
                fbb,
                &C2sDialogueResponseArgs {
                    interaction_id: Some(interaction_id),
                    node_id: Some(node_id),
                    kind: GenDialogueResponseKind(*kind as u8),
                    choice_id: Some(choice_id),
                    input_value: Some(input_value),
                },
            );
            (AnyC2s::C2sDialogueResponse, inner.as_union_value())
        }
        C2sMsg::ScreenFadeComplete {
            interaction_id,
            fade_id,
        } => {
            let interaction_id = fbb.create_string(interaction_id);
            let fade_id = fbb.create_string(fade_id);
            let inner = C2sScreenFadeComplete::create(
                fbb,
                &C2sScreenFadeCompleteArgs {
                    interaction_id: Some(interaction_id),
                    fade_id: Some(fade_id),
                },
            );
            (AnyC2s::C2sScreenFadeComplete, inner.as_union_value())
        }
        C2sMsg::TaskCommand {
            task_id,
            kind,
            expected_revision,
        } => {
            let task_id = fbb.create_string(task_id);
            let inner = C2sTaskCommand::create(
                fbb,
                &C2sTaskCommandArgs {
                    task_id: Some(task_id),
                    kind: GenTaskCommandKind(*kind as u8),
                    expected_revision: *expected_revision,
                },
            );
            (AnyC2s::C2sTaskCommand, inner.as_union_value())
        }
        C2sMsg::QuestionCommand {
            kind,
            source_index,
            answer,
            invitation_id,
        } => {
            let invitation_id = fbb.create_string(invitation_id);
            let inner = C2sQuestionCommand::create(
                fbb,
                &C2sQuestionCommandArgs {
                    kind: GenQuestionCommandKind(*kind as u8),
                    source_index: *source_index,
                    answer: *answer,
                    invitation_id: Some(invitation_id),
                },
            );
            (AnyC2s::C2sQuestionCommand, inner.as_union_value())
        }
        C2sMsg::AllocStat { stat, points } => {
            let s = fbb.create_string(stat);
            let inner = C2sAllocStat::create(
                fbb,
                &C2sAllocStatArgs {
                    stat: Some(s),
                    points: *points,
                },
            );
            (AnyC2s::C2sAllocStat, inner.as_union_value())
        }
        C2sMsg::UsePortal { portal_id } => {
            let pid = fbb.create_string(portal_id);
            // Preserve the old FlatBuffer slots as zero-valued compatibility
            // fields. Destination authority belongs only to the server.
            let dm = fbb.create_string("");
            let inner = C2sUsePortal::create(
                fbb,
                &C2sUsePortalArgs {
                    portal_id: Some(pid),
                    dest_map: Some(dm),
                    dest_x: 0,
                    dest_y: 0,
                },
            );
            (AnyC2s::C2sUsePortal, inner.as_union_value())
        }
        C2sMsg::SetPortrait { portrait } => {
            let inner = C2sSetPortrait::create(
                fbb,
                &C2sSetPortraitArgs {
                    portrait: *portrait,
                },
            );
            (AnyC2s::C2sSetPortrait, inner.as_union_value())
        }
        C2sMsg::SetPkMode { mode } => {
            let inner = C2sSetPkMode::create(fbb, &C2sSetPkModeArgs { mode: *mode });
            (AnyC2s::C2sSetPkMode, inner.as_union_value())
        }
        C2sMsg::Revive { method } => {
            let inner = C2sRevive::create(fbb, &C2sReviveArgs { method: *method });
            (AnyC2s::C2sRevive, inner.as_union_value())
        }
        C2sMsg::UseSkill {
            skill_id,
            skill_name,
            target_type,
            target_id,
            target_x,
            target_y,
            client_action_id,
        } => {
            let sid = fbb.create_string(skill_id);
            let sn = fbb.create_string(skill_name);
            let tid = fbb.create_string(target_id);
            let inner = C2sUseSkill::create(
                fbb,
                &C2sUseSkillArgs {
                    skill_name: Some(sn),
                    target_type: *target_type,
                    target_id: Some(tid),
                    target_x: *target_x,
                    target_y: *target_y,
                    skill_id: Some(sid),
                    client_action_id: *client_action_id,
                },
            );
            (AnyC2s::C2sUseSkill, inner.as_union_value())
        }
        C2sMsg::SkillCommand {
            kind,
            skill_id,
            slot,
        } => {
            let skill_id = fbb.create_string(skill_id);
            let inner = C2sSkillCommand::create(
                fbb,
                &C2sSkillCommandArgs {
                    kind: GenSkillCommandKind(*kind as u8),
                    skill_id: Some(skill_id),
                    slot: *slot,
                },
            );
            (AnyC2s::C2sSkillCommand, inner.as_union_value())
        }
        C2sMsg::Quit => {
            let inner = C2sQuit::create(fbb, &C2sQuitArgs {});
            (AnyC2s::C2sQuit, inner.as_union_value())
        }
        C2sMsg::CreateChar {
            name,
            gender,
            portrait,
            profession,
        } => {
            let name = fbb.create_string(name);
            let inner = C2sCreateChar::create(
                fbb,
                &C2sCreateCharArgs {
                    name: Some(name),
                    gender: *gender,
                    portrait: *portrait,
                    profession: *profession,
                },
            );
            (AnyC2s::C2sCreateChar, inner.as_union_value())
        }
        C2sMsg::DeleteChar { name } => {
            let name = fbb.create_string(name);
            let inner = C2sDeleteChar::create(fbb, &C2sDeleteCharArgs { name: Some(name) });
            (AnyC2s::C2sDeleteChar, inner.as_union_value())
        }
        _ => unreachable!("dispatched by c2s_encode::build_c2s_into"),
    }
}
