use super::c2s_basic::finish_c2s;
use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::FlatBufferBuilder;

pub fn encode_task_command(
    task_id: &str,
    kind: xlqy_app::TaskCommandKind,
    expected_revision: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let task_id = b.create_string(task_id);
    let message = p::C2sTaskCommand::create(
        &mut b,
        &p::C2sTaskCommandArgs {
            task_id: Some(task_id),
            kind: match kind {
                xlqy_app::TaskCommandKind::Reset => p::TaskCommandKind::Reset,
                xlqy_app::TaskCommandKind::Hint => p::TaskCommandKind::Hint,
            },
            expected_revision,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sTaskCommand, message.as_union_value())
}

pub fn encode_talk_to_npc(npc_id: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let npc_id = b.create_string(npc_id);
    let message = p::C2sTalkToNpc::create(
        &mut b,
        &p::C2sTalkToNpcArgs {
            npc_id: Some(npc_id),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sTalkToNpc, message.as_union_value())
}

pub fn encode_resource_action(npc_id: &str, interaction: xlqy_app::ResourceInteraction) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let npc_id = b.create_string(npc_id);
    let interaction = match interaction {
        xlqy_app::ResourceInteraction::Item => p::EntityInteraction::Item,
        xlqy_app::ResourceInteraction::Dig => p::EntityInteraction::Dig,
        xlqy_app::ResourceInteraction::Gather => p::EntityInteraction::Gather,
    };
    let message = p::C2sResourceAction::create(
        &mut b,
        &p::C2sResourceActionArgs {
            npc_id: Some(npc_id),
            interaction,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sResourceAction, message.as_union_value())
}

pub(super) fn fbs_dialogue_response_kind(kind: xlqy_app::DialogueResponseKind) -> p::DialogueResponseKind {
    match kind {
        xlqy_app::DialogueResponseKind::Continue => p::DialogueResponseKind::Continue,
        xlqy_app::DialogueResponseKind::Choose => p::DialogueResponseKind::Choose,
        xlqy_app::DialogueResponseKind::Close => p::DialogueResponseKind::Close,
        xlqy_app::DialogueResponseKind::SubmitInput => p::DialogueResponseKind::SubmitInput,
        xlqy_app::DialogueResponseKind::Cancel => p::DialogueResponseKind::Cancel,
    }
}

pub fn encode_dialogue_response(
    interaction_id: &str,
    node_id: &str,
    kind: xlqy_app::DialogueResponseKind,
    choice_id: &str,
    input_value: &str,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let interaction_id = b.create_string(interaction_id);
    let node_id = b.create_string(node_id);
    let choice_id = b.create_string(choice_id);
    let input_value = b.create_string(input_value);
    let message = p::C2sDialogueResponse::create(
        &mut b,
        &p::C2sDialogueResponseArgs {
            interaction_id: Some(interaction_id),
            node_id: Some(node_id),
            kind: fbs_dialogue_response_kind(kind),
            choice_id: Some(choice_id),
            input_value: Some(input_value),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sDialogueResponse, message.as_union_value())
}

pub fn encode_screen_fade_complete(interaction_id: &str, fade_id: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let interaction_id = b.create_string(interaction_id);
    let fade_id = b.create_string(fade_id);
    let message = p::C2sScreenFadeComplete::create(
        &mut b,
        &p::C2sScreenFadeCompleteArgs {
            interaction_id: Some(interaction_id),
            fade_id: Some(fade_id),
        },
    );
    finish_c2s(
        b,
        p::AnyC2s::C2sScreenFadeComplete,
        message.as_union_value(),
    )
}

pub(super) fn fbs_guild_decision(decision: xlqy_app::GuildDecision) -> p::GuildDecision {
    match decision {
        xlqy_app::GuildDecision::Reject => p::GuildDecision::Reject,
        xlqy_app::GuildDecision::Accept => p::GuildDecision::Accept,
    }
}

macro_rules! encode_guild_string_command {
    ($name:ident, $table:ident, $args:ident, $kind:ident, $field:ident) => {
        pub fn $name(client_request_id: u64, expected_revision: u64, value: &str) -> Vec<u8> {
            let mut b = FlatBufferBuilder::new();
            let value = b.create_string(value);
            let message = p::$table::create(
                &mut b,
                &p::$args {
                    client_request_id,
                    expected_revision,
                    $field: Some(value),
                },
            );
            finish_c2s(b, p::AnyC2s::$kind, message.as_union_value())
        }
    };
}

pub fn encode_guild_inspect(client_request_id: u64, target: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let target = b.create_string(target);
    let message = p::C2sGuildInspect::create(
        &mut b,
        &p::C2sGuildInspectArgs {
            client_request_id,
            target: Some(target),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sGuildInspect, message.as_union_value())
}

encode_guild_string_command!(
    encode_guild_create,
    C2sGuildCreate,
    C2sGuildCreateArgs,
    C2sGuildCreate,
    name
);
encode_guild_string_command!(
    encode_guild_apply,
    C2sGuildApply,
    C2sGuildApplyArgs,
    C2sGuildApply,
    officer
);
encode_guild_string_command!(
    encode_guild_invite,
    C2sGuildInvite,
    C2sGuildInviteArgs,
    C2sGuildInvite,
    target
);
encode_guild_string_command!(
    encode_guild_publish_notice,
    C2sGuildPublishNotice,
    C2sGuildPublishNoticeArgs,
    C2sGuildPublishNotice,
    text
);

pub fn encode_guild_application_decision(
    client_request_id: u64,
    expected_revision: u64,
    applicant: &str,
    decision: xlqy_app::GuildDecision,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let applicant = b.create_string(applicant);
    let message = p::C2sGuildApplicationDecision::create(
        &mut b,
        &p::C2sGuildApplicationDecisionArgs {
            client_request_id,
            expected_revision,
            applicant: Some(applicant),
            decision: fbs_guild_decision(decision),
        },
    );
    finish_c2s(
        b,
        p::AnyC2s::C2sGuildApplicationDecision,
        message.as_union_value(),
    )
}

pub fn encode_guild_invitation_decision(
    client_request_id: u64,
    expected_revision: u64,
    guild_name: &str,
    decision: xlqy_app::GuildDecision,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let guild_name = b.create_string(guild_name);
    let message = p::C2sGuildInvitationDecision::create(
        &mut b,
        &p::C2sGuildInvitationDecisionArgs {
            client_request_id,
            expected_revision,
            guild_name: Some(guild_name),
            decision: fbs_guild_decision(decision),
        },
    );
    finish_c2s(
        b,
        p::AnyC2s::C2sGuildInvitationDecision,
        message.as_union_value(),
    )
}

pub fn encode_guild_delete_notice(
    client_request_id: u64,
    expected_revision: u64,
    notice_id: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sGuildDeleteNotice::create(
        &mut b,
        &p::C2sGuildDeleteNoticeArgs {
            client_request_id,
            expected_revision,
            notice_id,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sGuildDeleteNotice, message.as_union_value())
}

macro_rules! encode_guild_two_string_command {
    ($name:ident, $table:ident, $args:ident, $kind:ident, $first:ident, $second:ident) => {
        pub fn $name(
            client_request_id: u64,
            expected_revision: u64,
            first: &str,
            second: &str,
        ) -> Vec<u8> {
            let mut b = FlatBufferBuilder::new();
            let first = b.create_string(first);
            let second = b.create_string(second);
            let message = p::$table::create(
                &mut b,
                &p::$args {
                    client_request_id,
                    expected_revision,
                    $first: Some(first),
                    $second: Some(second),
                },
            );
            finish_c2s(b, p::AnyC2s::$kind, message.as_union_value())
        }
    };
}

encode_guild_two_string_command!(
    encode_guild_assign_rank,
    C2sGuildAssignRank,
    C2sGuildAssignRankArgs,
    C2sGuildAssignRank,
    target,
    rank
);
encode_guild_two_string_command!(
    encode_guild_assign_title,
    C2sGuildAssignTitle,
    C2sGuildAssignTitleArgs,
    C2sGuildAssignTitle,
    target,
    title
);
encode_guild_two_string_command!(
    encode_guild_kick,
    C2sGuildKick,
    C2sGuildKickArgs,
    C2sGuildKick,
    target,
    reason
);
encode_guild_two_string_command!(
    encode_guild_transfer_master,
    C2sGuildTransferMaster,
    C2sGuildTransferMasterArgs,
    C2sGuildTransferMaster,
    target,
    reason
);

encode_guild_string_command!(
    encode_guild_leave,
    C2sGuildLeave,
    C2sGuildLeaveArgs,
    C2sGuildLeave,
    reason
);
encode_guild_string_command!(
    encode_guild_dissolve,
    C2sGuildDissolve,
    C2sGuildDissolveArgs,
    C2sGuildDissolve,
    reason
);

pub fn encode_guild_donate(client_request_id: u64, expected_revision: u64, gold: u64) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sGuildDonate::create(
        &mut b,
        &p::C2sGuildDonateArgs {
            client_request_id,
            expected_revision,
            gold,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sGuildDonate, message.as_union_value())
}
