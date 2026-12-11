//! Team grace (2026-11-23): a dropped member keeps their slot for 60 s.
use super::*;
use xlqy3_shared::models::ClientKind;

fn player(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        progress: xlqy3_shared::models::PlayerProgress {
            level: 30,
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
        conn: xlqy3_shared::models::ConnectionState {
            online_client: ClientKind::Desktop,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

/// 甲 leads 乙 and 丙, with shared experience and round-robin loot.
fn team() -> (PartyList, Instant) {
    let mut list = PartyList::new();
    list.create(&player("甲")).unwrap();
    list.accept_invite("甲", &player("乙")).unwrap();
    list.accept_invite("甲", &player("丙")).unwrap();
    list.set_exp_mode("甲", PartyExpMode::Shared).unwrap();
    list.set_item_mode("甲", PartyItemMode::RoundRobin).unwrap();
    (list, Instant::now())
}

fn roster(message: &S2cMsg) -> (String, Vec<(String, ClientKind)>, u8, u8) {
    let S2cMsg::TeamUpdate {
        leader,
        members,
        exp_mode,
        item_mode,
        ..
    } = message
    else {
        panic!("team update expected");
    };
    (
        leader.clone(),
        members
            .iter()
            .map(|m| (m.name.clone(), m.online_client))
            .collect(),
        *exp_mode,
        *item_mode,
    )
}

#[test]
fn a_dropped_member_keeps_the_slot_shown_offline_and_out_of_team_effects() {
    // Arrange
    let (mut list, now) = team();

    // Act
    let (update, recipients) = list.suspend("乙", now, TEAM_GRACE).unwrap();

    // Assert
    let (_, members, _, _) = roster(&update);
    assert_eq!(
        members,
        [
            ("甲".to_string(), ClientKind::Desktop),
            ("乙".to_string(), ClientKind::Unspecified),
            ("丙".to_string(), ClientKind::Desktop),
        ]
    );
    assert_eq!(recipients, ["甲", "丙"]);
    let party = list.find_by_member("甲").unwrap();
    assert_eq!(party.member_names(), ["甲", "丙"], "exp sharing skips 乙");
    assert!(list.find_by_member("乙").is_none());
    assert!(list.is_absent("乙"));
}

#[test]
fn a_reconnect_within_the_grace_restores_slot_and_modes() {
    // Arrange
    let (mut list, now) = team();
    list.suspend("乙", now, TEAM_GRACE).unwrap();

    // Act
    let (update, recipients) = list.resume(&player("乙"), 100).unwrap();

    // Assert
    let (leader, members, exp_mode, item_mode) = roster(&update);
    assert_eq!(leader, "甲");
    assert_eq!(
        members
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["甲", "乙", "丙"]
    );
    assert!(members.iter().all(|(_, kind)| *kind == ClientKind::Desktop));
    assert_eq!(
        (exp_mode, item_mode),
        (PartyExpMode::Shared as u8, PartyItemMode::RoundRobin as u8)
    );
    assert_eq!(recipients, ["甲", "乙", "丙"]);
    assert!(!list.is_absent("乙"));
}

#[test]
fn a_dropped_leader_hands_over_at_once_and_gets_it_back_on_return() {
    // Arrange
    let (mut list, now) = team();
    let (update, _) = list.suspend("甲", now, TEAM_GRACE).unwrap();
    let interim = roster(&update).0;
    // The interim leader keeps the team working: an invite succeeds.
    let invited = list.accept_invite_with_life_max("乙", &player("丁"), 100);

    // Act
    let (update, _) = list.resume(&player("甲"), 100).unwrap();

    // Assert
    assert_eq!(interim, "乙");
    assert!(invited.is_some(), "the interim leader can still invite");
    let (leader, members, _, _) = roster(&update);
    assert_eq!(leader, "甲");
    assert_eq!(members.first().map(|(name, _)| name.as_str()), Some("甲"));
    assert!(
        list.find_by_leader("甲").is_some(),
        "re-keyed under the returning leader"
    );
}

#[test]
fn the_interim_leader_can_kick_an_absent_member() {
    // Arrange
    let (mut list, now) = team();
    list.suspend("丙", now, TEAM_GRACE).unwrap();

    // Act
    let kicked = list.kick("甲", "丙");

    // Assert
    let (update, _, dissolved) = kicked.unwrap();
    assert!(!dissolved);
    assert_eq!(roster(&update).1.len(), 2);
    assert!(
        list.resume(&player("丙"), 100).is_none(),
        "the slot is gone"
    );
}

#[test]
fn after_the_grace_the_member_leaves_for_good() {
    // Arrange
    let (mut list, now) = team();
    list.suspend("甲", now, TEAM_GRACE).unwrap();
    let early = list.expire_absent(now + TEAM_GRACE - Duration::from_secs(1));

    // Act
    let expired = list.expire_absent(now + TEAM_GRACE);

    // Assert
    assert!(early.is_empty());
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0].name, "甲");
    assert!(expired[0].was_leader);
    let (update, recipients) = expired[0].team.clone().unwrap();
    assert_eq!(roster(&update).0, "乙");
    assert_eq!(roster(&update).1.len(), 2);
    assert_eq!(recipients, ["乙", "丙"]);
    assert!(list.resume(&player("甲"), 100).is_none());
}

#[test]
fn a_sole_member_team_dissolves_silently_after_the_grace() {
    // Arrange
    let mut list = PartyList::new();
    list.create(&player("独行")).unwrap();
    let now = Instant::now();
    list.suspend("独行", now, TEAM_GRACE).unwrap();

    // Act
    let expired = list.expire_absent(now + TEAM_GRACE);

    // Assert
    assert_eq!(expired.len(), 1);
    assert!(expired[0].team.is_none(), "nobody to notify");
    assert!(list.find_by_leader("独行").is_none());
}
