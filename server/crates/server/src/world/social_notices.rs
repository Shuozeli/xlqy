//! Source social notices: team (`SendTeamMsg`), guild (`SendGroupMsg`) and
//! partner presence (`SpcPartnerOnline`) lines, delivered through each
//! recipient's private session channel.

use crate::world::World;
use xlqy3_shared::chat_channel;
use xlqy3_shared::models::{PlayerState, S2cMsg};

fn send_to(world: &World, name: &str, message: &S2cMsg) {
    world.mailboxes.messages.post(name, message.clone());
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
        .find_by_member(name)
        .map(|party| (party.leader.clone(), party.member_names()));
    let result = world.parties.leave(name)?;
    if let (Some((old_leader, recipients)), false) = (before, result.2) {
        if old_leader == name {
            if let S2cMsg::TeamUpdate { leader, .. } = &result.0 {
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

/// A member's link dropped: keep their slot for the team grace. A dropped
/// leader hands the team to the next present member at once, so the team
/// reads `LeaveTeam`'s `%s把队长移交给了%s` now, naming that member.
pub(crate) fn suspend_with_notices(
    world: &mut World,
    name: &str,
    now: std::time::Instant,
    grace: std::time::Duration,
) -> Option<(S2cMsg, Vec<String>)> {
    let led = world
        .parties
        .find_by_member(name)
        .is_some_and(|party| party.leader == name);
    let result = world.parties.suspend(name, now, grace)?;
    if let (true, S2cMsg::TeamUpdate { leader, .. }) = (led, &result.0) {
        if leader != name {
            publish_team_notice(
                world,
                &result.1,
                xlqy3_shared::tr!("{}把队长移交给了{}", name, leader),
            );
        }
    }
    Some(result)
}

/// A team grace period ran out: the member leaves (`%s离开了队伍`). A
/// leader's handover was already announced when the link dropped.
pub(crate) fn announce_expired_absence(world: &World, expired: &crate::party::ExpiredAbsence) {
    let Some((_, recipients)) = &expired.team else {
        return;
    };
    publish_team_notice(
        world,
        recipients,
        xlqy3_shared::tr!("{}离开了队伍", expired.name),
    );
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
    if player.relations.partner.is_empty() {
        return;
    }
    let text = if online {
        xlqy3_shared::tr!("您的情侣『{}』上线了。", player.name)
    } else {
        xlqy3_shared::tr!("您的情侣『{}』下线了。", player.name)
    };
    send_to(
        world,
        &player.relations.partner,
        &chat_channel::system_text(text),
    );
}

#[cfg(test)]
mod tests {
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

    fn connect(world: &mut World, name: &str) -> mpsc::UnboundedReceiver<S2cMsg> {
        let (sender, receiver) = mpsc::unbounded_channel();
        world.mailboxes.messages.attach(name.into(), sender);
        receiver
    }

    fn drain(receiver: &mut mpsc::UnboundedReceiver<S2cMsg>) -> Vec<(u8, String, String)> {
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
        world
            .parties
            .accept_invite("队长甲", &player("队员乙"))
            .unwrap();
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
        world
            .parties
            .accept_invite("队长甲", &player("队员乙"))
            .unwrap();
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
    fn a_dropped_leader_hands_over_at_the_drop_naming_the_new_leader() {
        // Arrange
        let mut world = world();
        world.parties.create(&player("队长甲"));
        world
            .parties
            .accept_invite("队长甲", &player("队员乙"))
            .unwrap();
        let mut follower = connect(&mut world, "队员乙");
        let now = std::time::Instant::now();

        // Act
        suspend_with_notices(&mut world, "队长甲", now, crate::party::TEAM_GRACE);

        // Assert
        assert_eq!(
            drain(&mut follower),
            vec![team_line("队长甲把队长移交给了队员乙")]
        );
    }

    #[test]
    fn a_dropped_member_who_does_not_lead_hands_nothing_over() {
        // Arrange
        let mut world = world();
        world.parties.create(&player("队长甲"));
        world
            .parties
            .accept_invite("队长甲", &player("队员乙"))
            .unwrap();
        let mut leader = connect(&mut world, "队长甲");
        let now = std::time::Instant::now();

        // Act
        suspend_with_notices(&mut world, "队员乙", now, crate::party::TEAM_GRACE);

        // Assert
        assert!(drain(&mut leader).is_empty());
    }

    #[test]
    fn grace_expiry_after_a_later_transfer_names_no_handover_the_leader_never_made() {
        // Arrange: 甲 drops (乙 leads), then 乙 hands the team to 丙.
        let mut world = world();
        world.parties.create(&player("队长甲"));
        world
            .parties
            .accept_invite("队长甲", &player("队员乙"))
            .unwrap();
        world
            .parties
            .accept_invite("队长甲", &player("队员丙"))
            .unwrap();
        let mut third = connect(&mut world, "队员丙");
        let now = std::time::Instant::now();
        suspend_with_notices(&mut world, "队长甲", now, crate::party::TEAM_GRACE);
        world.parties.transfer_leader("队员乙", "队员丙").unwrap();
        drain(&mut third);

        // Act
        for expired in world.parties.expire_absent(now + crate::party::TEAM_GRACE) {
            announce_expired_absence(&world, &expired);
        }

        // Assert
        assert_eq!(drain(&mut third), vec![team_line("队长甲离开了队伍")]);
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
        actor.relations.partner = "情侣乙".into();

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
