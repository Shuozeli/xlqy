use super::super::XlqyPartyExt;
use super::*;
use xlqy3_shared::models::{ClientKind, PlayerState, S2cMsg};

const UP_MS: u64 = 1_800_000_000_000;
const DAY_MS: u64 = 24 * 60 * 60 * 1_000;

fn player(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        level: 30,
        life: 70,
        life_max: 100,
        online_client: ClientKind::Desktop,
        ..PlayerState::default()
    }
}

/// 甲 leads 乙 and 丙, with shared experience; loot goes round and it is 丙's
/// turn.
fn team() -> PartyList {
    let mut list = PartyList::new();
    list.create(&player("甲")).unwrap();
    list.accept_invite("甲", &player("乙")).unwrap();
    list.accept_invite("甲", &player("丙")).unwrap();
    list.set_exp_mode("甲", PartyExpMode::Shared).unwrap();
    list.set_item_mode("甲", PartyItemMode::RoundRobin).unwrap();
    let party = list.find_by_member_mut("甲").unwrap();
    party.next_round_robin();
    party.next_round_robin();
    list
}

fn after_a_restart(list: &PartyList, now_ms: u64) -> PartyList {
    let mut next = PartyList::new();
    next.bring_back(list.kept(1_000), now_ms, |_| true);
    next
}

fn come_back(list: &mut PartyList, name: &str) -> (String, Vec<String>) {
    let (update, _) = list
        .come_back(&player(name), 100)
        .expect("the place is kept");
    leader_and_online(&update)
}

fn leader_and_online(update: &S2cMsg) -> (String, Vec<String>) {
    let S2cMsg::TeamUpdate {
        leader, members, ..
    } = update
    else {
        panic!("team update expected");
    };
    let online = members.iter();
    let online = online.filter(|m| m.online_client != ClientKind::Unspecified);
    (leader.clone(), online.map(|m| m.name.clone()).collect())
}

/// Who gets the lead, second by second, in `seconds` from `from_ms` on.
fn seconds_pass(list: &mut PartyList, from_ms: u64, seconds: u64) -> Vec<(u64, String)> {
    let mut leads = Vec::new();
    for second in 0..=seconds {
        for went_on in list.pass_time(from_ms + second * 1_000) {
            leads.push((second, leader_and_online(&went_on.update).0));
        }
    }
    leads
}

#[test]
fn everybody_who_comes_back_finds_the_team_its_leader_and_its_rules() {
    // Arrange
    let mut list = after_a_restart(&team(), UP_MS);

    // Act
    come_back(&mut list, "丙");
    come_back(&mut list, "甲");
    let (leader, online) = come_back(&mut list, "乙");

    // Assert
    assert_eq!(leader, "甲");
    assert_eq!(online, ["甲", "乙", "丙"]);
    let party = list.find_by_member_mut("甲").unwrap();
    assert_eq!(party.exp_mode(), PartyExpMode::Shared);
    assert_eq!(party.item_mode(), PartyItemMode::RoundRobin);
}

#[test]
fn whose_turn_it_is_for_loot_survives() {
    // Arrange
    let list = team();

    // Act
    let mut next = after_a_restart(&list, UP_MS);

    // Assert
    for name in ["甲", "乙", "丙"] {
        come_back(&mut next, name);
    }
    let party = next.find_by_member_mut("甲").unwrap();
    assert_eq!(party.next_round_robin().as_deref(), Some("丙"));
}

#[test]
fn a_leader_has_three_minutes_from_when_the_server_is_up() {
    // Arrange
    let mut list = after_a_restart(&team(), UP_MS);
    let (while_away, _) = come_back(&mut list, "乙");

    // Act
    let leads = seconds_pass(&mut list, UP_MS, 200);

    // Assert
    assert_eq!(while_away, "甲");
    assert_eq!(leads, [(180, "乙".to_owned())]);
}

#[test]
fn who_comes_back_long_after_the_restart_waits_a_minute_for_the_lead() {
    // Arrange
    let mut list = after_a_restart(&team(), UP_MS);
    seconds_pass(&mut list, UP_MS, 170);

    // Act
    come_back(&mut list, "丙");
    let leads = seconds_pass(&mut list, UP_MS + 170_000, 100);

    // Assert
    assert_eq!(leads, [(60, "丙".to_owned())]);
}

#[test]
fn a_team_without_its_leader_reads_how_long_that_lasts() {
    // Arrange
    let mut list = after_a_restart(&team(), UP_MS);
    come_back(&mut list, "乙");
    let at = |list: &PartyList, second: u64| list.leader_away_text("乙", UP_MS + second * 1_000);

    // Act
    let before_the_first_second = at(&list, 0);
    seconds_pass(&mut list, UP_MS, 170);
    let later = at(&list, 170);
    seconds_pass(&mut list, UP_MS + 171_000, 9);
    let with_a_new_leader = at(&list, 180);

    // Assert
    let away =
        |seconds: u32| format!("队长不在线，约 {seconds} 秒后会自动转给在线的队员，请到时再试");
    assert_eq!(before_the_first_second, Some(away(180)));
    assert_eq!(later, Some(away(10)));
    assert_eq!(with_a_new_leader, None);
}

#[test]
fn the_seven_days_go_on_over_restarts() {
    // Arrange: nobody was online for two days when the server stopped.
    let mut list = team();
    for name in ["甲", "乙", "丙"] {
        list.go_offline(name).unwrap();
    }
    list.pass_time(UP_MS - 2 * DAY_MS);

    // Act
    let mut next = after_a_restart(&list, UP_MS);
    next.pass_time(UP_MS + 5 * DAY_MS - 1);
    let before = next.is_absent("甲");
    next.pass_time(UP_MS + 5 * DAY_MS);

    // Assert
    assert!(before && !next.is_absent("甲"));
}

#[test]
fn a_second_restart_before_anybody_is_back_changes_nothing() {
    // Arrange
    let once = after_a_restart(&team(), UP_MS);

    // Act
    let mut twice = after_a_restart(&once, UP_MS + 1_000);

    // Assert
    come_back(&mut twice, "乙");
    let (leader, online) = come_back(&mut twice, "甲");
    assert_eq!(leader, "甲");
    assert_eq!(online, ["甲", "乙"]);
}

#[test]
fn characters_that_are_no_more_are_not_brought_back() {
    // Arrange: 甲, who leads, was deleted; 独行 was alone.
    let mut list = team();
    list.create(&player("独行")).unwrap();
    let mut next = PartyList::new();

    // Act
    let teams = next.bring_back(list.kept(0), UP_MS, |name| !["甲", "独行"].contains(&name));

    // Assert
    assert_eq!(teams, 1);
    assert_eq!(come_back(&mut next, "丙").0, "乙");
    let party = next.find_by_member("丙").unwrap();
    assert_eq!(party.everybody().len(), 2);
}

#[test]
fn a_save_with_one_person_in_two_teams_puts_them_in_one() {
    // Arrange
    let mut kept = team().kept(0);
    let mut other = kept.teams[0].clone();
    other.members.retain(|member| member.name == "乙");
    other.leader = "乙".into();
    kept.teams.push(other);
    let mut list = PartyList::new();

    // Act
    let teams = list.bring_back(kept, UP_MS, |_| true);

    // Assert
    assert_eq!(teams, 1);
    assert_eq!(come_back(&mut list, "乙").0, "甲");
}

#[test]
fn life_and_turns_are_no_reason_to_save_but_people_and_rules_are() {
    // Arrange
    let mut list = team();
    let made = list.take_changed();

    // Act
    let mut hurt = player("乙");
    hurt.life = 5;
    list.sync_member(&hurt, 100);
    list.find_by_member_mut("甲").unwrap().next_round_robin();
    list.pass_time(UP_MS);
    let after_a_fight = list.take_changed();
    list.set_item_mode("甲", PartyItemMode::Free).unwrap();
    let new_rules = list.take_changed();
    list.leave("乙").unwrap();
    let without_one = list.take_changed();

    // Assert
    assert!(made && !after_a_fight && new_rules && without_one);
}
