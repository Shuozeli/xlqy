//! Team projections in the world: the party leader each member's copy
//! shows, and team updates sent to the members' message lanes.

use xlqy3_shared::models::{PlayerState, S2cMsg};

use super::{social_notices, World};

pub(crate) fn sync_party_online_projection(
    world: &mut World,
    member_names: &[String],
    leader: &str,
) {
    for member_name in member_names {
        if let Some(member) = world.online.get_mut(member_name) {
            member.party_leader = if member_name == leader {
                String::new()
            } else {
                leader.to_string()
            };
        }
    }
}

pub(crate) fn publish_private_team_update(
    world: &World,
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

pub(crate) fn publish_private_team_message(world: &World, exclude: &str, message: &S2cMsg) -> bool {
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

/// `update` goes to `members`, and their copies show who leads now.
fn publish_new_team(world: &mut World, members: &[String], update: &S2cMsg) {
    if let S2cMsg::TeamUpdate { leader, .. } = update {
        sync_party_online_projection(world, members, leader);
    }
    publish_private_team_update(world, members, "", update);
}

/// `name` leaves the world and stays in the team, shown as offline. At a
/// restart the teams stay as they are ([`crate::party::kept`]).
pub(crate) fn member_goes_offline(world: &mut World, name: &str) {
    if world.restarting {
        return;
    }
    if let Some((update, members)) = world.parties.go_offline(name) {
        publish_new_team(world, &members, &update);
    }
}

/// `player` enters the world: whoever is in a team is back in it at once.
pub(crate) fn member_comes_back(world: &mut World, player: &PlayerState) {
    let life_max = crate::effects::effective_player_stats(player, &world.data.skills).life_max;
    if let Some((update, members)) = world.parties.come_back(player, life_max) {
        publish_new_team(world, &members, &update);
        tracing::info!(character = %player.name, "is back in the team");
    }
}

/// The offline character `name` is no more.
pub(crate) fn member_is_deleted(world: &mut World, name: &str) {
    if let Some((update, members, false)) = social_notices::leave_team_with_notices(world, name) {
        publish_new_team(world, &members, &update);
    }
}

/// Once a second: the lead of leaders who stay away goes on.
pub(crate) fn pass_time_for_teams(world: &mut World) {
    let now_ms = world.simulation_clock.unix_time_ms();
    for went_on in world.parties.pass_time(now_ms) {
        publish_new_team(world, &went_on.recipients, &went_on.update);
        social_notices::announce_new_leader(world, &went_on);
    }
}

/// What somebody who enters the game reads about the team.
pub(crate) fn team_line(world: &World, name: &str) -> Option<String> {
    let party = world.parties.find_by_member(name)?;
    let offline = party.offline_count();
    let online = party.everybody().len() - offline;
    let leader = party.leader();
    Some(xlqy3_shared::tr!(
        "你还在队伍里，队长是{}，现在{}人在线，{}人离线",
        leader,
        online,
        offline
    ))
}
