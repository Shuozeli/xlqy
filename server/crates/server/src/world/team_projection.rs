//! Team projections in the world: the party leader each member's copy
//! shows, and team updates sent to the members' message lanes.

use xlqy3_shared::models::S2cMsg;

use super::social_notices;

pub(crate) fn sync_party_online_projection(
    world: &mut crate::world::World,
    member_names: &[String],
    leader: &str,
) {
    for member_name in member_names {
        if let Some(member) = world.online.get_mut(member_name) {
            member.conn.party_leader = if member_name == leader {
                String::new()
            } else {
                leader.to_string()
            };
        }
    }
}

pub(crate) fn publish_private_team_update(
    world: &crate::world::World,
    members: &[String],
    exclude: &str,
    message: &S2cMsg,
) {
    for member in members {
        if member == exclude {
            continue;
        }
        world.mailboxes.messages.post(member, message.clone());
    }
}

pub(crate) fn publish_private_team_message(
    world: &crate::world::World,
    exclude: &str,
    message: &S2cMsg,
) -> bool {
    let S2cMsg::TeamUpdate { members, .. } = message else {
        return false;
    };
    let recipients = members
        .iter()
        .map(|member| member.name.clone())
        .collect::<Vec<_>>();
    publish_private_team_update(world, &recipients, exclude, message);
    true
}

/// End the team grace periods that ran out: the member leaves with the
/// leave notice (a leader's handover was announced at the drop); a team
/// nobody is present in dissolves silently.
pub(crate) fn expire_team_grace(world: &mut crate::world::World) {
    let now = world.simulation_clock.now();
    for expired in world.parties.expire_absent(now) {
        social_notices::announce_expired_absence(world, &expired);
        if let Some((team_update, members)) = &expired.team {
            let leader = match team_update {
                S2cMsg::TeamUpdate { leader, .. } => leader.clone(),
                _ => String::new(),
            };
            sync_party_online_projection(world, members, &leader);
            publish_private_team_update(world, members, "", team_update);
        }
    }
}
