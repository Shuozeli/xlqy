//! Source social notices: team (`SendTeamMsg`), guild (`SendGroupMsg`) and
//! partner presence (`SpcPartnerOnline`) lines, delivered through each
//! recipient's private session channel.

use crate::world::World;
use xlqy3_shared::chat_channel;
use xlqy3_shared::models::{PlayerState, S2cMsg};

fn send_to(world: &World, name: &str, message: &S2cMsg) {
    world.mailboxes.messages.post(name, message.clone());
}

/// A line of the system to one player.
pub(crate) fn tell(world: &World, name: &str, text: String) {
    send_to(world, name, &chat_channel::system_text(text));
}

/// Source `SendTeamMsg` (GameServer GameMain.cpp:10810): CH_TEAM from
/// 组队消息 to every online member of the roster.
pub(crate) fn publish_team_notice(world: &World, members: &[String], text: impl Into<String>) {
    let notice = chat_channel::team_notice(text);
    for member in members {
        send_to(world, member, &notice);
    }
}

/// Source `LeaveTeam` (GameMain.cpp:10370-10403): a leaving leader first
/// hands the team over (`%s把队长移交给了%s`), then the team, the leaver
/// included, reads `%s离开了队伍`. A sole member dismisses the team silently.
pub(crate) fn leave_team_with_notices(
    world: &mut World,
    name: &str,
) -> Option<(S2cMsg, Vec<String>, bool)> {
    let before = world
        .parties
        .team_of(name)
        .map(|party| (party.leader().clone(), party.present_ids()));
    let result = world.parties.leave(name)?;
    if let (Some((old_leader, recipients)), false) = (before, result.2) {
        if old_leader == name {
            // Nobody else may be online; then nobody has the lead yet.
            let next = match &result.0 {
                S2cMsg::TeamUpdate { leader, .. } => world.parties.find_by_leader(leader),
                _ => None,
            };
            if let Some(leader) = next.map(crate::party::Party::leader) {
                publish_team_notice(
                    world,
                    &recipients,
                    xlqy3_shared::tr!("{}把队长移交给了{}", name, leader),
                );
            }
        }
        publish_team_notice(world, &recipients, xlqy3_shared::tr!("{}离开了队伍", name));
    }
    Some(result)
}

/// The leader stayed away, and somebody who is online leads now.
pub(crate) fn announce_new_leader(world: &World, went_on: &crate::party::LeadWentOn) {
    let S2cMsg::TeamUpdate { leader, .. } = &went_on.update else {
        return;
    };
    let text = xlqy3_shared::tr!("队长{}不在线，队长转给了{}", went_on.from, leader);
    publish_team_notice(world, &went_on.recipients, text);
}

/// Source `SendGroupMsg` (GameMain.cpp:10184): CH_GROUP from 帮派消息 to
/// every online member on the guild's current roster.
pub(crate) fn publish_guild_notice(world: &World, guild_name: &str, text: impl Into<String>) {
    let Some(guild) = world.guilds.guilds.get(guild_name) else {
        return;
    };
    let notice = chat_channel::guild_notice(guild_name, text);
    for member in &guild.member_order {
        send_to(world, member, &notice);
    }
}

/// Source `SpcPartnerOnline` (GameMain.cpp:11704-11722), called at login and
/// logout: the online partner reads `您的情侣『X』上线了。/下线了。`.
pub(crate) fn publish_partner_presence(world: &World, player: &PlayerState, online: bool) {
    if player.partner.is_empty() {
        return;
    }
    let text = if online {
        xlqy3_shared::tr!("您的情侣『{}』上线了。", player.name)
    } else {
        xlqy3_shared::tr!("您的情侣『{}』下线了。", player.name)
    };
    send_to(world, &player.partner, &chat_channel::social_line(text));
}

#[cfg(test)]
mod tests {
    use super::super::team_projection::{
        member_comes_back, member_goes_offline, member_is_deleted, pass_time_for_teams,
        team_line as team_line_of,
    };
    use super::*;
    use std::collections::HashMap;
    use tokio::sync::mpsc;

    fn world() -> World {
        World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        )
    }

    fn player(name: &str) -> PlayerState {
        PlayerState {
            name: name.into(),
            ..PlayerState::default()
        }
    }

    fn connect(world: &mut World, name: &str) -> mpsc::Receiver<S2cMsg> {
        let (sender, receiver) = mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
        world.mailboxes.messages.attach(name.into(), sender);
        receiver
    }

    fn drain(receiver: &mut mpsc::Receiver<S2cMsg>) -> Vec<(u8, String, String)> {
        let mut lines = Vec::new();
        while let Ok(message) = receiver.try_recv() {
            if let S2cMsg::Chat {
                channel,
                from,
                text,
                ..
            } = message
            {
                lines.push((channel, from, text));
            } else if let S2cMsg::SystemLine { text, .. } = message {
                lines.push((chat_channel::SYSTEM, String::new(), text));
            }
        }
        lines
    }

    fn team_line(text: &str) -> (u8, String, String) {
        (
            chat_channel::TEAM,
            chat_channel::TEAM_NOTICE_SENDER.into(),
            text.into(),
        )
    }

    #[test]
    fn a_leaving_member_and_the_rest_of_the_team_read_the_leave_line() {
        // Arrange
        let mut world = world();
        world.parties.create(&player("队长甲"));
        world.parties.accept_invite("队长甲", &player("队员乙")).unwrap();
        let mut leader = connect(&mut world, "队长甲");
        let mut leaver = connect(&mut world, "队员乙");

        // Act
        let result = leave_team_with_notices(&mut world, "队员乙");

        // Assert
        assert!(result.is_some_and(|(_, _, dissolved)| !dissolved));
        assert_eq!(drain(&mut leader), vec![team_line("队员乙离开了队伍")]);
        assert_eq!(drain(&mut leaver), vec![team_line("队员乙离开了队伍")]);
    }

    #[test]
    fn a_leaving_leader_hands_over_the_team_before_the_leave_line() {
        // Arrange
        let mut world = world();
        world.parties.create(&player("队长甲"));
        world.parties.accept_invite("队长甲", &player("队员乙")).unwrap();
        let mut follower = connect(&mut world, "队员乙");

        // Act
        leave_team_with_notices(&mut world, "队长甲");

        // Assert
        assert_eq!(
            drain(&mut follower),
            vec![
                team_line("队长甲把队长移交给了队员乙"),
                team_line("队长甲离开了队伍"),
            ]
        );
    }

    #[test]
    fn the_team_reads_who_leads_when_the_leader_stays_away() {
        // Arrange
        let mut world = world();
        world.parties.create(&player("队长甲"));
        world.parties.accept_invite("队长甲", &player("队员乙")).unwrap();
        let mut follower = connect(&mut world, "队员乙");
        member_goes_offline(&mut world, "队长甲");
        let start = world.simulation_clock.unix_time_ms();
        let set = |world: &mut World, ms| {
            world.set_simulation_clock(engine_clock::controlled_clock_start_paused(Some(ms)));
        };

        // Act
        set(&mut world, start);
        pass_time_for_teams(&mut world);
        let at_once = drain(&mut follower);
        set(&mut world, start + 60_000);
        pass_time_for_teams(&mut world);

        // Assert
        assert!(at_once.is_empty(), "{at_once:?}");
        assert_eq!(
            drain(&mut follower),
            vec![team_line("队长队长甲不在线，队长转给了队员乙")]
        );
    }

    #[test]
    fn a_leader_whose_team_is_offline_hands_the_lead_to_nobody() {
        // Arrange
        let mut world = world();
        world.parties.create(&player("队长甲"));
        world.parties.accept_invite("队长甲", &player("队员乙")).unwrap();
        world.parties.go_offline("队员乙").unwrap();
        let mut leader = connect(&mut world, "队长甲");

        // Act
        leave_team_with_notices(&mut world, "队长甲");

        // Assert
        assert_eq!(drain(&mut leader), vec![team_line("队长甲离开了队伍")]);
    }

    #[test]
    fn the_team_reads_that_a_deleted_character_is_gone() {
        // Arrange
        let mut world = world();
        world.parties.create(&player("队长甲"));
        world.parties.accept_invite("队长甲", &player("队员乙")).unwrap();
        world.parties.go_offline("队员乙").unwrap();
        let mut leader = connect(&mut world, "队长甲");

        // Act
        member_is_deleted(&mut world, "队员乙");

        // Assert
        assert_eq!(drain(&mut leader), vec![team_line("队员乙离开了队伍")]);
        assert_eq!(world.parties.find_by_member("队长甲").unwrap().everybody().len(), 1);
    }

    #[test]
    fn whoever_enters_the_game_reads_that_the_team_is_still_there() {
        // Arrange
        let mut world = world();
        world.parties.create(&player("队长甲"));
        world.parties.accept_invite("队长甲", &player("队员乙")).unwrap();
        member_goes_offline(&mut world, "队员乙");
        member_goes_offline(&mut world, "队长甲");

        // Act
        member_comes_back(&mut world, &player("队员乙"));
        let line = team_line_of(&world, "队员乙");
        let none = team_line_of(&world, "路人");

        // Assert
        let text = "你还在队伍里，队长是队长甲，现在1人在线，1人离线";
        assert_eq!((line.as_deref(), none), (Some(text), None));
    }

    #[test]
    fn a_sole_member_dismissing_the_team_sends_no_line() {
        // Arrange
        let mut world = world();
        world.parties.create(&player("队长甲"));
        let mut leader = connect(&mut world, "队长甲");

        // Act
        let result = leave_team_with_notices(&mut world, "队长甲");

        // Assert
        assert!(result.is_some_and(|(_, _, dissolved)| dissolved));
        assert!(drain(&mut leader).is_empty());
    }

    #[test]
    fn the_online_partner_reads_the_presence_line_as_a_system_message() {
        // Arrange
        let mut world = world();
        let mut spouse = connect(&mut world, "情侣乙");
        let mut actor = player("情侣甲");
        actor.partner = "情侣乙".into();

        // Act
        publish_partner_presence(&world, &actor, true);
        publish_partner_presence(&world, &actor, false);

        // Assert
        assert_eq!(
            drain(&mut spouse),
            vec![
                (
                    chat_channel::SYSTEM,
                    String::new(),
                    "您的情侣『情侣甲』上线了。".to_string()
                ),
                (
                    chat_channel::SYSTEM,
                    String::new(),
                    "您的情侣『情侣甲』下线了。".to_string()
                ),
            ]
        );
    }
}
