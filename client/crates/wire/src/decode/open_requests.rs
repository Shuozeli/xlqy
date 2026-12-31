//! Requests to join a guild: which of the open ones a message is about.

use xlqy_core::open_requests::is_guild_decision_for;
use xlqy_core::world::*;

/// A repeated invitation of a guild replaces its first one.
pub(super) fn guild_invitation(guild: &mut GuildSnap, invitation: &GuildInvitation) -> bool {
    match guild
        .pending_invitations
        .iter_mut()
        .find(|open| open.guild_name == invitation.guild_name)
    {
        Some(open) => *open = invitation.clone(),
        None => guild.pending_invitations.push(invitation.clone()),
    }
    true
}

/// The applicant is the key: two of them can send the same request id.
pub(super) fn guild_application(guild: &mut GuildSnap, application: &GuildApplication) -> bool {
    match guild
        .pending_applications
        .iter_mut()
        .find(|open| open.applicant == application.applicant)
    {
        Some(open) => *open = application.clone(),
        None => guild.pending_applications.push(application.clone()),
    }
    true
}

/// The result says which request it is about by the id that this client gave
/// it (`guild_decision_id`).
pub(super) fn guild_result(guild: &mut GuildSnap, result: &GuildCommandResult) -> bool {
    let id = result.client_request_id;
    match result.operation {
        GuildOperation::DecideInvitation if result.ok => guild
            .pending_invitations
            .retain(|open| !is_guild_decision_for(id, &open.guild_name)),
        // The guild changed in the meantime: the next click counts.
        GuildOperation::DecideInvitation => {
            for open in &mut guild.pending_invitations {
                open.guild_revision = result.guild_revision;
            }
        }
        GuildOperation::DecideApplication if result.ok => guild
            .pending_applications
            .retain(|open| !is_guild_decision_for(id, &open.applicant)),
        _ => {}
    }
    guild.last_command_result = Some(result.clone());
    true
}
