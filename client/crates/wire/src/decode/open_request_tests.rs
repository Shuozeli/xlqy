//! Several requests waiting at the same time (`xlqy_core::open_requests`).

use super::*;
use xlqy_core::open_requests::guild_decision_id;

fn apply(world: &mut WorldSnapshot, events: impl IntoIterator<Item = S2cKind>) {
    for event in events {
        apply_s2c_to_world(world, &event);
    }
}

fn applies(applicant: &str, active: bool) -> S2cKind {
    S2cKind::TeamApplication {
        applicant: applicant.into(),
        active,
    }
}

fn asks_for_a_trade(name: &str) -> S2cKind {
    S2cKind::TradeInvitation(TradeInvitation {
        requester_id: format!("entity/player/{name}"),
        requester_name: name.into(),
    })
}

fn applicants(world: &WorldSnapshot) -> Vec<&str> {
    let applications = world.pending_team_applications.iter();
    applications.map(|open| open.applicant.as_str()).collect()
}

fn traders(world: &WorldSnapshot) -> Vec<&str> {
    let requests = world.pending_trade_invitations.iter();
    requests.map(|open| open.requester_name.as_str()).collect()
}

fn invites_to(guild: &str, until: u64) -> S2cKind {
    S2cKind::GuildInvitation(GuildInvitation {
        // Every inviter counts its own requests: two can have the same id.
        request_id: 1,
        guild_name: guild.into(),
        inviter: format!("{guild}帮主"),
        expires_at_unix_ms: until,
        guild_revision: 3,
    })
}

fn guilds(world: &WorldSnapshot) -> Vec<&str> {
    let invitations = world.guild.pending_invitations.iter();
    invitations.map(|open| open.guild_name.as_str()).collect()
}

#[test]
fn a_second_application_waits_behind_the_first() {
    // Arrange
    let mut world = WorldSnapshot::default();
    apply(&mut world, [applies("甲", true), applies("乙", true)]);
    let both = applicants(&world).join(" ");

    // Act: the server closes 甲 and shows 乙, which is there already.
    apply(&mut world, [applies("甲", false), applies("乙", true)]);

    // Assert
    assert_eq!(both, "甲 乙");
    assert_eq!(applicants(&world), ["乙"]);
}

#[test]
fn a_leader_who_hands_the_team_over_has_no_applications_left() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.char.name = "队长".into();
    apply(&mut world, [applies("甲", true)]);

    // Act
    let team = TeamSnap {
        leader: "队员".into(),
        members: vec![TeamMember::default(), TeamMember::default()],
        ..Default::default()
    };
    apply(
        &mut world,
        [S2cKind::TeamUpdate {
            team,
            userdata: None,
        }],
    );

    // Assert
    assert!(applicants(&world).is_empty());
}

#[test]
fn a_trade_message_ends_only_the_request_it_is_about() {
    // Arrange
    let mut world = WorldSnapshot::default();
    let asked = ["甲", "乙", "丙"].map(asks_for_a_trade);
    apply(&mut world, asked);

    // Act
    let declined = TradeSnap {
        former_partner: "乙".into(),
        reason: "invitation-declined".into(),
        ..Default::default()
    };
    apply(&mut world, [S2cKind::TradeState(declined)]);

    // Assert
    assert_eq!(traders(&world), ["甲", "丙"]);
}

#[test]
fn an_open_trade_ends_every_request() {
    // Arrange
    let mut world = WorldSnapshot::default();
    apply(&mut world, ["甲", "乙"].map(asks_for_a_trade));

    // Act
    let opened = TradeSnap {
        partner: "甲".into(),
        ..Default::default()
    };
    apply(&mut world, [S2cKind::TradeState(opened)]);

    // Assert
    assert!(traders(&world).is_empty());
}

#[test]
fn the_answer_to_one_guild_leaves_the_invitation_of_the_other() {
    // Arrange
    let mut world = WorldSnapshot::default();
    apply(
        &mut world,
        [invites_to("青云会", 0), invites_to("逍遥帮", 0)],
    );

    // Act: the second one is answered first.
    let rejected = GuildCommandResult {
        client_request_id: guild_decision_id(5, "逍遥帮"),
        operation: GuildOperation::DecideInvitation,
        ok: true,
        reason: String::new(),
        guild_revision: 3,
    };
    apply(&mut world, [S2cKind::GuildCommandResult(rejected)]);

    // Assert
    assert_eq!(guilds(&world), ["青云会"]);
}

#[test]
fn guild_requests_end_with_the_clock_of_the_server() {
    // Arrange
    let mut world = WorldSnapshot::default();
    apply(
        &mut world,
        [invites_to("青云会", 60_000), invites_to("逍遥帮", 90_000)],
    );

    // Act
    let heartbeat = S2cKind::Heartbeat {
        server_time_ms: 60_000,
        sequence: 1,
        session_revision: 1,
    };
    let changed = apply_s2c_to_world(&mut world, &heartbeat);

    // Assert
    assert!(changed);
    assert_eq!(guilds(&world), ["逍遥帮"]);
}
