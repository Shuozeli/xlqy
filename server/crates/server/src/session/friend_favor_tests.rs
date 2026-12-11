//! Source `AddFriendFavor` (GameServer GameMain.cpp:7293-7325): a teammate
//! who no longer lists this player is erased from the 好友列表 and 删除好友 is
//! sent, so the name leaves the friend list instead of staying at 好感 0.

use super::*;
use crate::world::World;

fn player(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "favor-trial".into(),
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

fn befriend(player: &mut PlayerState, name: &str) {
    set_ordinary_friend(player, name, true);
}

fn world_with_team(own: &PlayerState, mate: &PlayerState) -> World {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.parties.create(own);
    world.parties.accept_invite(&own.name, mate).expect("join");
    world.online.insert(own.name.clone(), own.clone());
    world.online.insert(mate.name.clone(), mate.clone());
    world
}

#[test]
fn a_one_sided_teammate_friend_is_removed_from_the_friend_list() {
    // Arrange: 甲 lists 乙, but 乙 no longer lists 甲.
    let mut own = player("甲");
    befriend(&mut own, "乙");
    let mate = player("乙");
    let world = world_with_team(&own, &mate);

    // Act
    let outcome = add_source_friend_favor(&mut own, &world, 1);

    // Assert
    assert_eq!(outcome.removed, vec!["乙".to_string()]);
    assert!(own.relations.friends.is_empty());
    assert!(!own
        .quests
        .task_state
        .source_values
        .get("好友列表")
        .is_some_and(|values| values.contains_key("乙")));
}

#[test]
fn a_mutual_teammate_friend_gains_favor_and_stays() {
    // Arrange
    let mut own = player("甲");
    befriend(&mut own, "乙");
    let mut mate = player("乙");
    befriend(&mut mate, "甲");
    let world = world_with_team(&own, &mate);

    // Act
    let outcome = add_source_friend_favor(&mut own, &world, 1);

    // Assert
    assert!(outcome.removed.is_empty());
    // GameMain.cpp:7310-7314 pushes the new 好感 with NM_SPC_FRIEND.
    assert!(outcome.favor_changed);
    assert_eq!(own.relations.friends, vec!["乙".to_string()]);
    assert_eq!(crate::task_state::source_value(&own, "好友列表", "乙"), 1);
}

#[test]
fn an_ordinary_friend_profile_shows_the_source_default_relation() {
    // Arrange
    let mut own = player("甲");
    befriend(&mut own, "乙");

    // Act
    let relation = friend_profile_relation(&own, "乙");

    // Assert: UserDataLog.cpp:181 GetString(Name, "关系", "无").
    assert_eq!(relation, "无");
}
