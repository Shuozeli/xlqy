use super::*;
use crate::{Gender, OnlineClient, TeamMember, WorldSnapshot};

fn member(name: &str, prof: &str, gender: Gender, hp: [i64; 2], leader: bool) -> TeamMember {
    TeamMember {
        name: name.into(),
        level: 30,
        prof: prof.into(),
        hp,
        is_leader: leader,
        gender,
        online_client: OnlineClient::Desktop,
        ..Default::default()
    }
}

fn world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "队员乙".into();
    world.team.leader = "队长甲".into();
    world.team.members = vec![
        member("队长甲", "释家", Gender::Male, [300, 600], true),
        member("队员乙", "儒家", Gender::Female, [50, 200], false),
        member("队员丙", "道家", Gender::Female, [0, 0], false),
    ];
    world
}

#[test]
fn rows_follow_roster_order_with_source_head_frames() {
    // Arrange
    let world = world();

    // Act
    let rows = team_hud_rows(&world);

    // Assert: Profession * 2 + Sex over 释家/儒家/道家.
    let frames: Vec<_> = rows
        .iter()
        .map(|row| (row.name.as_str(), row.frame))
        .collect();
    assert_eq!(frames, [("队长甲", 0), ("队员乙", 3), ("队员丙", 5)]);
    assert!(rows[0].leader && !rows[1].leader && !rows[2].leader);
    assert!(rows[1].me && !rows[0].me);
}

#[test]
fn profession_less_member_uses_the_first_source_frame_pair() {
    // Arrange
    let mut world = world();
    world.team.members = vec![member("散人丁", "", Gender::Female, [1, 1], false)];

    // Act
    let rows = team_hud_rows(&world);

    // Assert
    assert_eq!(rows[0].frame, 1);
}

#[test]
fn own_row_uses_the_live_character_life() {
    // Arrange
    let mut world = world();
    world.char.life = [180, 200];

    // Act
    let rows = team_hud_rows(&world);

    // Assert
    assert_eq!(rows[1].life, [180, 200]);
    assert_eq!(rows[0].life, [300, 600]);
}

#[test]
fn life_fraction_is_clamped_and_safe_for_unknown_maximum() {
    // Arrange
    let mut world = world();
    world.team.members[0].hp = [900, 600];

    // Act
    let rows = team_hud_rows(&world);

    // Assert
    assert_eq!(rows[0].life_fraction(), 1.0);
    assert_eq!(rows[1].life_fraction(), 0.25);
    assert_eq!(rows[2].life_fraction(), 0.0);
}

#[test]
fn a_member_without_a_client_is_offline_and_has_no_life_to_show() {
    // Arrange: older servers send the last life of somebody who is away.
    let mut world = world();
    world.team.members[0].online_client = OnlineClient::Unknown;
    world.team.members[1].online_client = OnlineClient::Unknown;

    // Act
    let rows = team_hud_rows(&world);

    // Assert
    assert!(rows[0].offline && rows[0].leader);
    assert_eq!(rows[0].life_fraction(), 0.0);
    assert!(!rows[1].offline, "whoever looks is there");
    assert!(!rows[2].offline);
}

#[test]
fn no_team_projects_no_rows() {
    // Arrange
    let mut world = world();
    world.team.members.clear();

    // Act
    let rows = team_hud_rows(&world);

    // Assert
    assert!(rows.is_empty());
}
