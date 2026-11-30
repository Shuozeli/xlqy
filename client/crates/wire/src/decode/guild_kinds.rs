//! 帮派 enum bridges (fbs discriminant → core enum).
use super::p;
use xlqy_core::world::{
    GuildMemberDeltaKind, GuildNoticeDeltaKind, GuildOperation, GuildViewScope,
};

pub(super) fn guild_view_scope(value: p::GuildViewScope) -> Option<GuildViewScope> {
    match value {
        p::GuildViewScope::Own => Some(GuildViewScope::Own),
        p::GuildViewScope::Other => Some(GuildViewScope::Other),
        _ => None,
    }
}

pub(super) fn guild_member_delta_kind(
    value: p::GuildMemberDeltaKind,
) -> Option<GuildMemberDeltaKind> {
    match value {
        p::GuildMemberDeltaKind::Upsert => Some(GuildMemberDeltaKind::Upsert),
        p::GuildMemberDeltaKind::Remove => Some(GuildMemberDeltaKind::Remove),
        _ => None,
    }
}

pub(super) fn guild_notice_delta_kind(
    value: p::GuildNoticeDeltaKind,
) -> Option<GuildNoticeDeltaKind> {
    match value {
        p::GuildNoticeDeltaKind::Upsert => Some(GuildNoticeDeltaKind::Upsert),
        p::GuildNoticeDeltaKind::Remove => Some(GuildNoticeDeltaKind::Remove),
        _ => None,
    }
}

pub(super) fn guild_operation(value: p::GuildOperation) -> Option<GuildOperation> {
    match value {
        p::GuildOperation::Inspect => Some(GuildOperation::Inspect),
        p::GuildOperation::Create => Some(GuildOperation::Create),
        p::GuildOperation::Apply => Some(GuildOperation::Apply),
        p::GuildOperation::DecideApplication => Some(GuildOperation::DecideApplication),
        p::GuildOperation::Invite => Some(GuildOperation::Invite),
        p::GuildOperation::DecideInvitation => Some(GuildOperation::DecideInvitation),
        p::GuildOperation::PublishNotice => Some(GuildOperation::PublishNotice),
        p::GuildOperation::DeleteNotice => Some(GuildOperation::DeleteNotice),
        p::GuildOperation::AssignRank => Some(GuildOperation::AssignRank),
        p::GuildOperation::AssignTitle => Some(GuildOperation::AssignTitle),
        p::GuildOperation::Kick => Some(GuildOperation::Kick),
        p::GuildOperation::Leave => Some(GuildOperation::Leave),
        p::GuildOperation::TransferMaster => Some(GuildOperation::TransferMaster),
        p::GuildOperation::Dissolve => Some(GuildOperation::Dissolve),
        p::GuildOperation::Donate => Some(GuildOperation::Donate),
        _ => None,
    }
}
