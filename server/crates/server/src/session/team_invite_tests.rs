//! 邀请加入 from the team window while already in a team.
//!
//! Source `InviteJoinTeam` (GameServer GameMain.cpp:10428-10467): the leader of
//! an existing team may invite any teamless player; a non-leader gets 你不是队长
//! and a six-member team gets 队伍人数已满 before the target is contacted.

use super::*;
use crate::world::{MapInstance, World};
use std::collections::HashSet;
use xlqy3_shared::models::C2sMsg;

const MAP: &str = "team-invite-trial";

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
        ..PlayerState::default()
    }
}

fn world_with_team(members: &[&str], outsider: &str) -> SharedWorld {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    let leader = member(members[0]);
    world.parties.create(&leader);
    for name in &members[1..] {
        world
            .parties
            .accept_invite(members[0], &member(name))
            .expect("member joins");
    }
    for name in members.iter().copied().chain(std::iter::once(outsider)) {
        world.online.insert(name.into(), member(name));
    }
    crate::world::share(world)
}

async fn invite(player: &mut PlayerState, world: &SharedWorld, target: &str) -> Vec<String> {
    texts(
        &send(
            player,
            world,
            C2sMsg::TeamInvite {
                target: target.into(),
            },
        )
        .await,
    )
}

fn texts(messages: &[S2cMsg]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|message| match message {
            S2cMsg::Chat { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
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
    .expect("team handler");
    let messages = crate::session::outgoing::game_messages(&response);
    messages
}

async fn accept(player: &mut PlayerState, world: &SharedWorld, leader: &str) -> Vec<S2cMsg> {
    send(
        player,
        world,
        C2sMsg::TeamAccept {
            leader: leader.into(),
        },
    )
    .await
}

fn closes_prompt(messages: &[S2cMsg]) -> bool {
    messages
        .iter()
        .any(|message| matches!(message, S2cMsg::TeamInvitation { active: false, .. }))
}

#[tokio::test]
async fn team_leader_can_invite_a_teamless_player_while_in_a_team() {
    // Arrange
    let world = world_with_team(&["队长甲", "队员乙"], "路人丙");
    let mut leader = member("队长甲");

    // Act
    let texts = invite(&mut leader, &world, "路人丙").await;

    // Assert
    assert_eq!(texts, vec!["已向路人丙发送组队邀请".to_string()]);
    assert_eq!(
        world
            .lease()
            .await
            .pending_party_invites
            .get("路人丙")
            .map(String::as_str),
        Some("队长甲")
    );
}

#[tokio::test]
async fn a_full_team_refuses_the_invite_before_contacting_the_target() {
    // Arrange
    let world = world_with_team(&["队长甲", "乙", "丙", "丁", "戊", "己"], "路人庚");
    let mut leader = member("队长甲");

    // Act
    let texts = invite(&mut leader, &world, "路人庚").await;

    // Assert
    assert_eq!(texts, vec!["队伍人数已满".to_string()]);
    assert!(world.lease().await.pending_party_invites.is_empty());
}

#[tokio::test]
async fn a_team_member_who_is_not_leader_cannot_invite() {
    // Arrange
    let world = world_with_team(&["队长甲", "队员乙"], "路人丙");
    let mut follower = member("队员乙");

    // Act
    let texts = invite(&mut follower, &world, "路人丙").await;

    // Assert
    assert_eq!(texts, vec!["你不是队长".to_string()]);
    assert!(world.lease().await.pending_party_invites.is_empty());
}

#[tokio::test]
async fn a_teamless_player_cannot_invite_and_no_team_is_created() {
    // Arrange: source InviteJoinTeam requires an existing team.
    let world = world_with_team(&["队长甲"], "路人丙");
    world.lease().await.parties.leave("队长甲");
    let mut loner = member("队长甲");

    // Act
    let texts = invite(&mut loner, &world, "路人丙").await;

    // Assert
    assert_eq!(texts, vec!["你还没有创建队伍".to_string()]);
    let w = world.lease().await;
    assert!(w.parties.find_by_member("队长甲").is_none());
    assert!(w.pending_party_invites.is_empty());
}

#[tokio::test]
async fn a_target_on_another_map_cannot_be_invited() {
    // Arrange: the source looks the target up on the inviter's map only.
    let world = world_with_team(&["队长甲"], "路人丙");
    world
        .lease()
        .await
        .online
        .get_mut("路人丙")
        .unwrap()
        .location
        .map = "other-map".into();
    let mut leader = member("队长甲");

    // Act
    let texts = invite(&mut leader, &world, "路人丙").await;

    // Assert
    assert_eq!(texts, vec!["目标玩家不在同一地图".to_string()]);
    assert!(world.lease().await.pending_party_invites.is_empty());
}

#[tokio::test]
async fn accepting_after_the_inviter_left_refuses_without_creating_a_party() {
    // Arrange: 队长甲 invites, then leaves the team before the answer.
    let world = world_with_team(&["队长甲"], "路人丙");
    {
        let mut w = world.lease().await;
        w.pending_party_invites
            .insert("路人丙".into(), "队长甲".into());
        w.parties.leave("队长甲");
    }
    let mut invitee = member("路人丙");

    // Act
    let messages = accept(&mut invitee, &world, "队长甲").await;

    // Assert
    assert_eq!(texts(&messages), vec!["对方没有组队".to_string()]);
    assert!(closes_prompt(&messages));
    let w = world.lease().await;
    assert!(w.parties.find_by_member("路人丙").is_none());
    assert!(w.parties.find_by_member("队长甲").is_none());
    assert!(w.pending_party_invites.is_empty());
}

#[tokio::test]
async fn accepting_after_the_inviter_handed_over_leadership_refuses() {
    // Arrange
    let world = world_with_team(&["队长甲", "队员乙"], "路人丙");
    {
        let mut w = world.lease().await;
        w.pending_party_invites
            .insert("路人丙".into(), "队长甲".into());
        w.parties
            .transfer_leader("队长甲", "队员乙")
            .expect("transfer");
    }
    let mut invitee = member("路人丙");

    // Act
    let messages = accept(&mut invitee, &world, "队长甲").await;

    // Assert: the real party is untouched and its index still points to it.
    assert_eq!(texts(&messages), vec!["对方不是队长".to_string()]);
    let w = world.lease().await;
    assert!(w.parties.find_by_member("路人丙").is_none());
    let party = w.parties.find_by_member("队长甲").expect("inviter's team");
    assert_eq!(party.leader, "队员乙");
    assert_eq!(party.member_names(), vec!["队长甲", "队员乙"]);
}

#[tokio::test]
async fn accepting_into_a_full_team_says_the_team_is_full() {
    // Arrange
    let world = world_with_team(&["队长甲", "乙", "丙", "丁", "戊", "己"], "路人庚");
    world
        .lease()
        .await
        .pending_party_invites
        .insert("路人庚".into(), "队长甲".into());
    let mut invitee = member("路人庚");

    // Act
    let messages = accept(&mut invitee, &world, "队长甲").await;

    // Assert
    assert_eq!(texts(&messages), vec!["队伍人数已满".to_string()]);
    assert!(closes_prompt(&messages));
    assert!(world
        .lease()
        .await
        .parties
        .find_by_member("路人庚")
        .is_none());
}

#[tokio::test]
async fn accepting_a_valid_invitation_joins_the_inviter_team() {
    // Arrange
    let world = world_with_team(&["队长甲"], "路人丙");
    world
        .lease()
        .await
        .pending_party_invites
        .insert("路人丙".into(), "队长甲".into());
    let mut invitee = member("路人丙");

    // Act
    let messages = accept(&mut invitee, &world, "队长甲").await;

    // Assert
    assert!(messages.iter().any(|message| matches!(
        message,
        S2cMsg::TeamUpdate { leader, members, .. } if leader == "队长甲" && members.len() == 2
    )));
    let w = world.lease().await;
    let party = w.parties.find_by_member("路人丙").expect("joined");
    assert_eq!(party.member_names(), vec!["队长甲", "路人丙"]);
}

async fn inspect(
    viewer: &mut PlayerState,
    world: &SharedWorld,
    kind: TeamControlKind,
) -> Vec<S2cMsg> {
    send(
        viewer,
        world,
        C2sMsg::TeamControl {
            kind,
            target: "路人丙".into(),
            mode: 0,
        },
    )
    .await
}

#[tokio::test]
async fn attributes_inspect_any_player_on_the_same_map() {
    // Arrange: source SeeState/SeeEquip need no shared team.
    let world = world_with_team(&["队长甲"], "路人丙");
    let mut viewer = member("队长甲");

    // Act
    let attributes = inspect(&mut viewer, &world, TeamControlKind::InspectAttributes).await;

    // Assert: the viewer's own roster rides along unchanged.
    assert!(matches!(
        attributes.as_slice(),
        [S2cMsg::TeamUpdate { leader, members, inspection: Some(inspection), .. }]
            if leader == "队长甲" && members.len() == 1 && inspection.name == "路人丙"
    ));
}

#[tokio::test]
async fn a_teamless_viewer_inspects_equipment_with_an_empty_roster() {
    // Arrange
    let world = world_with_team(&["队长甲"], "路人丙");
    world.lease().await.parties.leave("队长甲");
    let mut viewer = member("队长甲");

    // Act
    let equipment = inspect(&mut viewer, &world, TeamControlKind::InspectEquipment).await;

    // Assert
    assert!(matches!(
        equipment.as_slice(),
        [S2cMsg::TeamUpdate { leader, members, inspection: Some(inspection), .. }]
            if leader.is_empty() && members.is_empty() && inspection.name == "路人丙"
    ));
}

#[tokio::test]
async fn coordinates_stay_teammate_only() {
    // Arrange
    let world = world_with_team(&["队长甲"], "路人丙");
    let mut viewer = member("队长甲");

    // Act
    let coordinates = inspect(&mut viewer, &world, TeamControlKind::InspectCoordinates).await;

    // Assert
    assert!(coordinates.is_empty());
}

#[tokio::test]
async fn inspection_refuses_a_player_on_another_map() {
    // Arrange
    let world = world_with_team(&["队长甲"], "路人丙");
    world
        .lease()
        .await
        .online
        .get_mut("路人丙")
        .unwrap()
        .location
        .map = "other-map".into();
    let mut viewer = member("队长甲");

    // Act
    let other_map = inspect(&mut viewer, &world, TeamControlKind::InspectAttributes).await;

    // Assert
    assert!(other_map.is_empty());
}
