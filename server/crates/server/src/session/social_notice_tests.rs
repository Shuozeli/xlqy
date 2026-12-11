//! Source social notices and refusals (SOC-04, SOC-05, SOC-08, SOC-10,
//! SOC-13, SOC-15): team lines from 组队消息 (GameServer GameMain.cpp
//! 10352-10822), guild lines from 帮派消息 (9603-9951) and the friend
//! outcome lines of Friend.cpp NewFriend/DelFriend.

use super::*;
use crate::world::{MapInstance, World};
use std::collections::HashSet;
use tokio::sync::mpsc::UnboundedReceiver;
use xlqy3_shared::chat_channel;
use xlqy3_shared::models::C2sMsg;

const MAP: &str = "social-notice-trial";

fn member(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 500,
            y: 400,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 20,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 100,
            ..Default::default()
        },
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 1_000,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

fn empty_world() -> World {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    world
}

fn connect(world: &mut World, player: &PlayerState) -> UnboundedReceiver<S2cMsg> {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
    world.mailboxes.messages.attach(player.name.clone(), sender);
    world.online.insert(player.name.clone(), player.clone());
    receiver
}

/// A team led by `members[0]`, every member online with a private channel.
fn team_world(members: &[&str]) -> (SharedWorld, Vec<UnboundedReceiver<S2cMsg>>) {
    let mut world = empty_world();
    world.parties.create(&member(members[0]));
    for name in &members[1..] {
        world
            .parties
            .accept_invite(members[0], &member(name))
            .expect("member joins");
    }
    let receivers = members
        .iter()
        .map(|name| connect(&mut world, &member(name)))
        .collect();
    (crate::world::share(world), receivers)
}

fn chat_lines(messages: impl IntoIterator<Item = S2cMsg>) -> Vec<(u8, String, String)> {
    messages
        .into_iter()
        .filter_map(|message| match message {
            S2cMsg::Chat {
                channel,
                from,
                text,
                ..
            } => Some((channel, from, text)),
            _ => None,
        })
        .collect()
}

fn drain(receiver: &mut UnboundedReceiver<S2cMsg>) -> Vec<(u8, String, String)> {
    let mut messages = Vec::new();
    while let Ok(message) = receiver.try_recv() {
        messages.push(message);
    }
    chat_lines(messages)
}

fn team_line(text: &str) -> (u8, String, String) {
    (
        chat_channel::TEAM,
        chat_channel::TEAM_NOTICE_SENDER.into(),
        text.into(),
    )
}

fn system_line(text: &str) -> (u8, String, String) {
    (chat_channel::SYSTEM, String::new(), text.into())
}

fn decode_frames(response: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(response)
}

async fn send(player: &mut PlayerState, world: &SharedWorld, message: C2sMsg) -> Vec<S2cMsg> {
    let mut response = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );
    handle_msg_inner(
        message,
        CommandOrigin::Client,
        player,
        world,
        &mut response,
        &mut None,
        &mut visibility,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &HashMap::new(),
        &HashSet::new(),
        &mut Vec::new(),
    )
    .await
    .expect("social handler");
    decode_frames(&response)
}

fn control(kind: TeamControlKind, target: &str, mode: u8) -> C2sMsg {
    C2sMsg::TeamControl {
        kind,
        target: target.into(),
        mode,
    }
}

#[tokio::test]
async fn kicking_a_member_tells_the_whole_team_including_the_kicked_member() {
    // Arrange
    let (world, mut receivers) = team_world(&["队长甲", "队员乙", "队员丙"]);
    let mut leader = member("队长甲");

    // Act
    send(
        &mut leader,
        &world,
        C2sMsg::TeamKick {
            target: "队员乙".into(),
        },
    )
    .await;

    // Assert
    for receiver in &mut receivers {
        assert_eq!(drain(receiver), vec![team_line("队员乙被踢出了队伍")]);
    }
}

#[tokio::test]
async fn a_member_who_is_not_leader_reads_you_are_not_leader_on_kick() {
    // Arrange
    let (world, _receivers) = team_world(&["队长甲", "队员乙"]);
    let mut follower = member("队员乙");

    // Act
    let messages = send(
        &mut follower,
        &world,
        C2sMsg::TeamKick {
            target: "队长甲".into(),
        },
    )
    .await;

    // Assert
    assert_eq!(chat_lines(messages), vec![system_line("你不是队长")]);
}

#[tokio::test]
async fn creating_a_team_while_in_one_reads_already_in_team() {
    // Arrange
    let (world, _receivers) = team_world(&["队长甲", "队员乙"]);
    let mut follower = member("队员乙");

    // Act
    let messages = send(
        &mut follower,
        &world,
        control(TeamControlKind::Create, "", 0),
    )
    .await;

    // Assert
    assert_eq!(chat_lines(messages), vec![system_line("你已经组队了")]);
}

#[tokio::test]
async fn transferring_leadership_tells_the_team_and_a_non_leader_is_refused() {
    // Arrange
    let (world, mut receivers) = team_world(&["队长甲", "队员乙"]);
    let mut leader = member("队长甲");
    let mut follower = member("队员乙");
    let refused = send(
        &mut follower,
        &world,
        control(TeamControlKind::TransferLeader, "队长甲", 0),
    )
    .await;

    // Act
    send(
        &mut leader,
        &world,
        control(TeamControlKind::TransferLeader, "队员乙", 0),
    )
    .await;

    // Assert
    assert_eq!(chat_lines(refused), vec![system_line("你不是队长")]);
    for receiver in &mut receivers {
        assert_eq!(
            drain(receiver),
            vec![team_line("队长甲把队长移交给了队员乙")]
        );
    }
}

#[tokio::test]
async fn a_non_leader_changing_a_distribution_mode_reads_you_are_not_leader() {
    // Arrange
    let (world, _receivers) = team_world(&["队长甲", "队员乙"]);
    let mut follower = member("队员乙");

    // Act
    let messages = send(
        &mut follower,
        &world,
        control(TeamControlKind::SetItemMode, "", 1),
    )
    .await;

    // Assert
    assert_eq!(chat_lines(messages), vec![system_line("你不是队长")]);
}

#[tokio::test]
async fn applying_to_a_member_who_is_not_leader_reads_the_source_refusal() {
    // Arrange
    let (world, _receivers) = team_world(&["队长甲", "队员乙"]);
    world
        .lease()
        .await
        .online
        .insert("路人丙".into(), member("路人丙"));
    let mut applicant = member("路人丙");

    // Act
    let messages = send(
        &mut applicant,
        &world,
        control(TeamControlKind::Apply, "队员乙", 0),
    )
    .await;

    // Assert
    assert_eq!(chat_lines(messages), vec![system_line("对方不是队长")]);
}

#[tokio::test]
async fn an_accepted_application_tells_the_whole_team_the_member_joined() {
    // Arrange
    let (world, mut receivers) = team_world(&["队长甲"]);
    let mut applicant_rx = {
        let mut w = world.lease().await;
        w.pending_party_applications
            .insert("队长甲".into(), "路人丙".into());
        connect(&mut w, &member("路人丙"))
    };
    let mut leader = member("队长甲");

    // Act
    send(
        &mut leader,
        &world,
        control(TeamControlKind::AcceptApplication, "路人丙", 0),
    )
    .await;

    // Assert
    assert_eq!(
        drain(&mut receivers[0]),
        vec![team_line("路人丙加入了队伍")]
    );
    assert_eq!(
        drain(&mut applicant_rx),
        vec![team_line("路人丙加入了队伍")]
    );
}

#[tokio::test]
async fn a_leader_accepting_an_application_while_full_reads_the_source_refusal() {
    // Arrange
    let (world, _receivers) = team_world(&["队长甲", "乙", "丙", "丁", "戊", "己"]);
    {
        let mut w = world.lease().await;
        w.pending_party_applications
            .insert("队长甲".into(), "路人庚".into());
        connect(&mut w, &member("路人庚"));
    }
    let mut leader = member("队长甲");

    // Act
    let messages = send(
        &mut leader,
        &world,
        control(TeamControlKind::AcceptApplication, "路人庚", 0),
    )
    .await;

    // Assert
    assert_eq!(chat_lines(messages), vec![system_line("队伍人数已满")]);
}

/// A guild founded by `master` with `members` joined, all online.
async fn guild_world(
    master: &str,
    members: &[&str],
) -> (
    SharedWorld,
    PlayerState,
    Vec<(PlayerState, UnboundedReceiver<S2cMsg>)>,
) {
    let mut world = empty_world();
    let mut founder = member(master);
    world.guilds.create("青云帮", &mut founder).expect("guild");
    world.guilds.guilds.get_mut("青云帮").unwrap().money = 10_000;
    let mut joined = Vec::new();
    for name in members {
        let mut player = member(name);
        world.guilds.join("青云帮", &mut player).expect("join");
        let receiver = connect(&mut world, &player);
        joined.push((player, receiver));
    }
    connect(&mut world, &founder);
    (crate::world::share(world), founder, joined)
}

#[tokio::test]
async fn leaving_a_guild_tells_the_remaining_members_with_the_reason() {
    // Arrange
    let (world, _founder, mut joined) = guild_world("帮主甲", &["帮众乙", "帮众丙"]).await;
    let (mut leaver, _) = joined.remove(0);

    // Act
    send(
        &mut leaver,
        &world,
        C2sMsg::GuildLeave {
            client_request_id: 1,
            expected_revision: 0,
            reason: "另谋高就".into(),
        },
    )
    .await;

    // Assert
    assert_eq!(
        drain(&mut joined[0].1),
        vec![(
            chat_channel::GUILD,
            chat_channel::GUILD_NOTICE_SENDER.into(),
            "帮众乙因为另谋高就离开了『青云帮』".to_string()
        )]
    );
}

#[tokio::test]
async fn refusing_a_guild_invitation_tells_the_inviter_on_the_same_map() {
    // Arrange
    let mut world = empty_world();
    let mut master = member("帮主甲");
    world.guilds.create("青云帮", &mut master).expect("guild");
    let mut inviter_rx = connect(&mut world, &master);
    let mut invitee = member("路人乙");
    connect(&mut world, &invitee);
    world
        .guilds
        .invite(&master, &invitee, u64::MAX)
        .expect("invite");
    let world = crate::world::share(world);

    // Act
    send(
        &mut invitee,
        &world,
        C2sMsg::GuildInvitationDecision {
            client_request_id: 1,
            expected_revision: 0,
            guild_name: "青云帮".into(),
            decision: xlqy3_shared::models::GuildDecision::Reject,
        },
    )
    .await;

    // Assert
    assert_eq!(
        drain(&mut inviter_rx),
        vec![system_line("对方拒绝加入你的帮派")]
    );
}

#[tokio::test]
async fn refusing_a_friend_request_tells_the_requester() {
    // Arrange
    let mut world = empty_world();
    let mut acceptor = member("好友甲");
    let mut requester_rx = connect(&mut world, &member("好友乙"));
    world
        .pending_friend_invites
        .insert(acceptor.name.clone(), "好友乙".into());
    let world = crate::world::share(world);
    let mut response = crate::session::Out::new();

    // Act
    handle_authoritative_friend_command(
        C2sMsg::FriendDecision {
            requester: "好友乙".into(),
            accept: false,
        },
        "account",
        &mut 0,
        &mut acceptor,
        &world,
        "",
        &mut response,
    )
    .await
    .expect("friend decision");

    // Assert
    assert_eq!(
        drain(&mut requester_rx),
        vec![system_line("对方拒绝加你为好友")]
    );
}

#[tokio::test]
async fn deleting_a_friend_logs_the_line_on_both_sides() {
    // Arrange
    let mut world = empty_world();
    let mut actor = member("好友甲");
    actor.relations.friends.push("好友乙".into());
    let mut other = member("好友乙");
    other.relations.friends.push("好友甲".into());
    let mut other_rx = connect(&mut world, &other);
    connect(&mut world, &actor);
    let world = crate::world::share(world);
    let mut response = crate::session::Out::new();

    // Act
    handle_authoritative_friend_command(
        C2sMsg::FriendRemove {
            name: "好友乙".into(),
        },
        "account",
        &mut 0,
        &mut actor,
        &world,
        "",
        &mut response,
    )
    .await
    .expect("friend remove");

    // Assert
    assert_eq!(
        chat_lines(decode_frames(&response)),
        vec![system_line("好友乙已不是你的好友")]
    );
    assert_eq!(
        drain(&mut other_rx),
        vec![system_line("好友甲已不是你的好友")]
    );
}
