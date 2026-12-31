//! Members who are offline stay in their team and count for nothing else.
use super::*;
use xlqy3_shared::models::ClientKind;

const NOON_MS: u64 = 1_800_000_000_000;
const DAY_MS: u64 = 24 * 60 * 60 * 1_000;

fn player(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        level: 30,
        life: 100,
        life_max: 100,
        online_client: ClientKind::Desktop,
        ..PlayerState::default()
    }
}

/// 甲 leads 乙 and 丙, with shared experience and round-robin loot.
fn team() -> PartyList {
    let mut list = PartyList::new();
    list.create(&player("甲")).unwrap();
    list.accept_invite("甲", &player("乙")).unwrap();
    list.accept_invite("甲", &player("丙")).unwrap();
    list.set_exp_mode("甲", PartyExpMode::Shared).unwrap();
    list.set_item_mode("甲", PartyItemMode::RoundRobin).unwrap();
    list
}

fn leader(message: &S2cMsg) -> &str {
    let S2cMsg::TeamUpdate { leader, .. } = message else {
        panic!("team update expected");
    };
    leader
}

/// Name, client kind and life of everybody in the list.
fn rows(message: &S2cMsg) -> Vec<(&str, ClientKind, i32)> {
    let S2cMsg::TeamUpdate { members, .. } = message else {
        panic!("team update expected");
    };
    let mut rows = Vec::new();
    for member in members {
        rows.push((member.name.as_str(), member.online_client, member.life));
    }
    rows
}

/// Let `seconds` pass, second by second, and say who gets the lead when.
fn seconds_pass(list: &mut PartyList, from_ms: u64, seconds: u64) -> Vec<(u64, String)> {
    let mut leads = Vec::new();
    for second in 0..=seconds {
        for went_on in list.pass_time(from_ms + second * 1_000) {
            leads.push((second, leader(&went_on.update).to_owned()));
        }
    }
    leads
}

#[test]
fn whoever_goes_offline_keeps_the_place_in_the_list_without_life_and_client() {
    // Arrange
    let mut list = team();

    // Act
    let (update, recipients) = list.go_offline("乙").unwrap();

    // Assert
    assert_eq!(
        rows(&update),
        [
            ("甲", ClientKind::Desktop, 100),
            ("乙", ClientKind::Unspecified, 0),
            ("丙", ClientKind::Desktop, 100),
        ]
    );
    assert_eq!(recipients, ["甲", "丙"]);
}

#[test]
fn whoever_is_offline_is_no_teammate_for_anything_that_counts() {
    // Arrange
    let mut list = team();

    // Act
    list.go_offline("乙").unwrap();

    // Assert
    let party = list.find_by_member("甲").unwrap();
    assert_eq!(party.members().len(), 2);
    assert_eq!(party.present_ids(), ["甲", "丙"]);
    assert!(!XlqyPartyExt::contains(party, "乙"));
    assert_eq!(list.source_snapshots()[0].members, ["甲", "丙"]);
    assert!(list.find_by_member("乙").is_none());
}

#[test]
fn a_member_stays_for_as_long_as_somebody_is_online() {
    // Arrange
    let mut list = team();
    list.go_offline("乙").unwrap();

    // Act
    for day in 0..400 {
        list.pass_time(NOON_MS + day * DAY_MS);
    }

    // Assert
    assert!(list.is_absent("乙"));
    let (update, _) = list.come_back(&player("乙"), 100).unwrap();
    assert!(rows(&update).iter().all(|row| row.1 == ClientKind::Desktop));
    assert_eq!(list.find_by_member("甲").unwrap().members().len(), 3);
}

#[test]
fn a_leader_who_is_back_within_a_minute_still_leads() {
    // Arrange
    let mut list = team();
    let (update, _) = list.go_offline("甲").unwrap();
    let while_away = leader(&update).to_owned();

    // Act
    let leads = seconds_pass(&mut list, NOON_MS, 59);
    let (update, _) = list.come_back(&player("甲"), 100).unwrap();
    let later = seconds_pass(&mut list, NOON_MS + 60_000, 120);

    // Assert
    assert_eq!(while_away, "甲");
    assert!(leads.is_empty() && later.is_empty());
    assert_eq!(leader(&update), "甲");
}

#[test]
fn after_a_minute_the_next_in_the_list_who_is_online_leads_for_good() {
    // Arrange: 乙 leads, and the next one, 丙, is away too.
    let mut list = team();
    list.transfer_leader("甲", "乙").unwrap();
    list.go_offline("丙").unwrap();
    list.go_offline("乙").unwrap();

    // Act
    let leads = seconds_pass(&mut list, NOON_MS, 61);
    let (update, _) = list.come_back(&player("乙"), 100).unwrap();

    // Assert
    assert_eq!(leads, [(60, "甲".to_owned())]);
    assert_eq!(
        leader(&update),
        "甲",
        "the lead does not come back by itself"
    );
    assert_eq!(list.pass_time(NOON_MS + DAY_MS).len(), 0);
}

#[test]
fn the_new_leader_can_give_the_lead_back() {
    // Arrange
    let mut list = team();
    list.go_offline("甲").unwrap();
    seconds_pass(&mut list, NOON_MS, 60);
    list.come_back(&player("甲"), 100).unwrap();

    // Act
    let (update, _) = list.transfer_leader("乙", "甲").unwrap();

    // Assert
    assert_eq!(leader(&update), "甲");
}

#[test]
fn whoever_comes_online_first_gets_the_lead_after_a_minute() {
    // Arrange
    let mut list = team();
    for name in ["甲", "乙", "丙"] {
        list.go_offline(name).unwrap();
    }
    let nobody_there = seconds_pass(&mut list, NOON_MS, 300);

    // Act
    list.come_back(&player("丙"), 100).unwrap();
    let leads = seconds_pass(&mut list, NOON_MS + 301_000, 60);

    // Assert
    assert!(
        nobody_there.is_empty(),
        "the leader stays: {nobody_there:?}"
    );
    assert_eq!(leads, [(60, "丙".to_owned())]);
}

#[test]
fn a_team_without_anybody_online_is_given_up_after_seven_days() {
    // Arrange
    let mut list = team();
    for name in ["甲", "乙", "丙"] {
        list.go_offline(name).unwrap();
    }
    list.pass_time(NOON_MS);

    // Act
    list.pass_time(NOON_MS + 7 * DAY_MS - 1);
    let before = list.is_absent("甲");
    list.pass_time(NOON_MS + 7 * DAY_MS);

    // Assert
    assert!(before);
    assert!(!list.is_absent("甲") && list.kept(0).teams.is_empty());
    assert!(list.create(&player("乙")).is_some(), "free for a new team");
}

#[test]
fn a_visit_starts_the_seven_days_anew() {
    // Arrange
    let mut list = PartyList::new();
    list.create(&player("独行")).unwrap();
    list.go_offline("独行").unwrap();
    list.pass_time(NOON_MS);

    // Act
    list.come_back(&player("独行"), 100).unwrap();
    list.pass_time(NOON_MS + 6 * DAY_MS);
    list.go_offline("独行").unwrap();
    list.pass_time(NOON_MS + 6 * DAY_MS);
    list.pass_time(NOON_MS + 12 * DAY_MS);

    // Assert
    assert!(list.is_absent("独行"));
}

#[test]
fn offline_members_take_a_place_and_the_refusal_says_so() {
    // Arrange
    let mut list = PartyList::new();
    list.create(&player("甲")).unwrap();
    for name in ["乙", "丙", "丁", "戊", "己"] {
        list.accept_invite("甲", &player(name)).unwrap();
    }
    let all_online = list.full_text("甲");
    list.go_offline("乙").unwrap();
    list.go_offline("丙").unwrap();

    // Act
    let joined = list.accept_invite("甲", &player("庚"));
    let text = list.full_text("甲");
    list.kick("甲", "乙").unwrap();
    let after_a_kick = list.accept_invite("甲", &player("庚"));

    // Assert
    assert!(joined.is_none());
    assert_eq!(all_online, "队伍人数已满");
    assert_eq!(
        text,
        "队伍人数已满，其中2人离线，队长可以把离线的队员移出队伍"
    );
    assert!(after_a_kick.is_some());
}

#[test]
fn somebody_who_was_kicked_while_offline_comes_back_without_a_team() {
    // Arrange
    let mut list = team();
    list.go_offline("丙").unwrap();

    // Act
    let (update, _, dissolved) = list.kick("甲", "丙").unwrap();

    // Assert
    assert!(!dissolved);
    assert_eq!(rows(&update).len(), 2);
    assert!(list.come_back(&player("丙"), 100).is_none());
    assert!(list.create(&player("丙")).is_some());
}

#[test]
fn only_a_leader_who_is_online_kicks_and_nobody_who_is_offline_gets_the_lead() {
    // Arrange
    let mut list = team();
    list.go_offline("丙").unwrap();

    // Act
    let lead_to_absent = list.transfer_leader("甲", "丙");
    let kick_by_member = list.kick("乙", "丙");
    list.go_offline("甲").unwrap();
    let invite = list.accept_invite_with_life_max("乙", &player("丁"), 100);

    // Assert
    assert!(lead_to_absent.is_none() && kick_by_member.is_none() && invite.is_none());
}

#[test]
fn loot_passes_over_whoever_is_offline_and_keeps_the_order() {
    // Arrange: the first thing went to 甲, the next one is for 乙.
    let mut list = team();
    let turn = |list: &mut PartyList| {
        let party = list.find_by_member_mut("甲").unwrap();
        party.take_loot_owner("甲")
    };
    let first = turn(&mut list);
    list.go_offline("乙").unwrap();

    // Act
    let without = [turn(&mut list), turn(&mut list), turn(&mut list)];
    list.come_back(&player("乙"), 100).unwrap();
    let with = [turn(&mut list), turn(&mut list)];

    // Assert
    assert_eq!(first, "甲");
    assert_eq!(without, ["丙", "甲", "丙"]);
    assert_eq!(with, ["甲", "乙"]);
}

#[test]
fn when_the_last_one_online_leaves_the_others_still_have_their_team() {
    // Arrange
    let mut list = team();
    list.go_offline("乙").unwrap();
    list.go_offline("丙").unwrap();

    // Act
    let (_, recipients, dissolved) = list.leave("甲").unwrap();
    list.come_back(&player("丙"), 100).unwrap();
    let leads = seconds_pass(&mut list, NOON_MS, 60);

    // Assert
    assert!(!dissolved && recipients.is_empty());
    assert_eq!(leads, [(60, "丙".to_owned())]);
    assert_eq!(list.find_by_member("丙").unwrap().everybody().len(), 2);
}

#[test]
fn a_new_name_keeps_the_place_of_somebody_who_is_offline() {
    // Arrange
    let mut list = team();
    list.go_offline("甲").unwrap();

    // Act
    let (update, _) = list.rename_member("甲", "新名").unwrap();

    // Assert
    assert_eq!((leader(&update), rows(&update)[0].0), ("新名", "新名"));
    assert!(list.come_back(&player("甲"), 100).is_none());
    assert!(list.come_back(&player("新名"), 100).is_some());
}

#[test]
fn nobody_is_in_two_teams() {
    // Arrange
    let mut list = team();
    list.create(&player("丁")).unwrap();
    list.go_offline("乙").unwrap();

    // Act
    let joined = list.accept_invite("丁", &player("乙"));
    let created = list.create(&player("乙"));
    let renamed = list.rename_member("丁", "乙");

    // Assert
    assert!(joined.is_none() && created.is_none() && renamed.is_none());
}

#[test]
fn a_change_of_class_and_level_shows_after_the_next_login() {
    // Arrange
    let mut list = team();
    list.go_offline("乙").unwrap();
    let mut changed = player("乙");
    changed.level = 31;
    changed.profession = xlqy3_shared::models::Profession::Taoist;

    // Act
    let (update, _) = list.come_back(&changed, 250).unwrap();

    // Assert
    let S2cMsg::TeamUpdate { members, .. } = update else {
        panic!("team update expected");
    };
    let member = &members[1];
    assert_eq!((member.level, member.life_max), (31, 250));
    assert_eq!(member.profession, changed.profession);
}
