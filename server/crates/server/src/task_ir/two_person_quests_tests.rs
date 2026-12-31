//! Quests for two, asked for by one or by the wrong one: what the player is
//! told, and when.

use super::couple_rewards_tests::pair;
use super::eight_immortals::is_call;
use super::event_rewards_tests::{hero, Street};
use super::tests::source_connections;
use super::two_person_quests::{
    people, refusals, OneOfTwo, Person, ONE_OF_TWO, PAUSE, TELL, TELL_WHO,
};
use super::*;
use crate::daily_limits::Daily;
use crate::task_state::{set_source_log, set_source_var};
use xlqy3_shared::models::Gender;

const LINE: &str = "这是双人任务，要两个人组队后一起来。";
const FISHER: &str = r"talk\杭州城\渔翁.txt";
/// He lets a character without a team pass, so he needs a pair to refuse.
const SELLER: &str = r"talk\太湖\阴阳书生.txt";
/// It looks at the level that the script before it left.
const LEVEL_OF_ANOTHER: &str = r"task\主线任务\杜十娘奖励2.txt";
const LOVE: &str = r"task\活动\千年之恋奖励.txt";

/// Somebody with a partner who is not in the game.
fn alone_in(street: &mut Street) -> PlayerState {
    street.online = Some(source_connections(1, Vec::new()));
    let mut player = hero(Daily::Tokens, 0);
    player.partner = "甲".into();
    player
}

fn stand_at(player: &mut PlayerState, steps: &[(&str, std::ops::RangeInclusive<i32>)]) {
    for (task, step) in steps {
        set_source_var(player, task, *step.start()).unwrap();
    }
}

fn person(script: &str) -> &'static Person {
    people().find(|person| person.script == script).unwrap()
}

/// `player` and the partner are a team of two, and the partner is in sight
/// or not.
fn with_the_partner(street: &mut Street, player: &mut PlayerState, in_sight: bool) {
    pair(street, player, "甲", "太公垂钓");
    let near = crate::world::SourceClientPlayerSnapshot {
        name: "甲".into(),
        gender: Gender::Female as u8,
        level: 100,
        profession: 0,
        asc_class: 0,
    };
    let near = Vec::from_iter(in_sight.then_some(near));
    street.online.as_mut().unwrap().client_players = Some(near);
}

/// The other one is `gender` and stands at `steps`.
fn the_other_stands_at(street: &mut Street, gender: Gender, steps: &[(&str, i32)]) {
    let online = street.online.as_mut().unwrap();
    let near = online.client_players.as_mut().unwrap();
    near[0].gender = gender as u8;
    let other = &mut online.player_list.players[0];
    other.gender = gender;
    for (task, step) in steps {
        let variables = &mut other.teammate_query.task_variables;
        variables.insert(task.to_string(), *step);
    }
}

fn first_steps(one: &OneOfTwo) -> Vec<(&'static str, i32)> {
    let steps = one.steps.iter();
    steps.map(|(task, step)| (*task, *step.start())).collect()
}

/// `player` is the one that `one` does not deal with: a man who has done his
/// part, or a woman who has not begun with hers.
fn make_the_wrong_one(player: &mut PlayerState, one: &OneOfTwo) {
    let (gender, step) = match one.wanted {
        Gender::Female => (Gender::Male, 2),
        Gender::Male => (Gender::Female, 0),
    };
    player.gender = gender;
    set_source_var(player, "太公垂钓", 2).unwrap();
    set_source_var(player, "青炔火玉", step).unwrap();
}

/// Asks until the script is over or waits for an answer. Returns what the
/// player is told.
fn talk(street: &Street, player: &mut PlayerState, id: &str) -> Vec<String> {
    let script = street.ir.script(id).expect(id);
    let mut session = TaskDialogueSession::new(script, "路人".into(), player).unwrap();
    let runtime = TaskRuntime {
        items: Some(&street.items),
        ir: Some(&street.ir),
        online_players: street.online.as_ref(),
        ..TaskRuntime::default()
    };
    let advance = session.start_inner(player, runtime).expect(id);
    advance.effects.system_messages
}

#[test]
fn whoever_comes_alone_is_told_that_it_takes_two() {
    let mut street = Street::with("路人");
    for person in people().filter(|person| person.script != SELLER) {
        for steps in person.steps {
            // Arrange
            let mut player = alone_in(&mut street);
            stand_at(&mut player, steps);

            // Act
            let told = talk(&street, &mut player, person.script);

            // Assert
            assert_eq!(told, [LINE], "{} {steps:?}", person.script);
        }
    }
}

#[test]
fn a_partner_too_far_away_is_a_missing_one() {
    let mut street = Street::with("路人");
    for person in people() {
        // Arrange
        let mut player = alone_in(&mut street);
        with_the_partner(&mut street, &mut player, false);
        stand_at(&mut player, person.steps[0]);

        // Act
        let told = talk(&street, &mut player, person.script);

        // Assert
        assert_eq!(told, [LINE], "{}", person.script);
    }
}

#[test]
fn somebody_else_in_the_team_is_not_the_partner() {
    let mut street = Street::with("路人");
    for person in people().filter(|person| person.couples) {
        // Arrange
        let mut player = alone_in(&mut street);
        with_the_partner(&mut street, &mut player, true);
        player.partner = "乙".into();
        stand_at(&mut player, person.steps[0]);

        // Act
        let told = talk(&street, &mut player, person.script);

        // Assert
        assert_eq!(told, [LINE], "{}", person.script);
    }
}

#[test]
fn whoever_has_no_step_there_is_told_nothing() {
    let mut street = Street::with("路人");
    for person in people() {
        // Arrange
        let mut player = alone_in(&mut street);
        with_the_partner(&mut street, &mut player, false);
        for (task, _) in person.steps.iter().copied().flatten() {
            set_source_var(&mut player, task, 9).unwrap();
        }

        // Act
        let told = talk(&street, &mut player, person.script);

        // Assert
        assert!(told.is_empty(), "{}", person.script);
    }
}

#[test]
fn whoever_has_no_partner_is_not_told_of_the_quests_of_couples() {
    let mut street = Street::with("路人");
    for person in people().filter(|person| person.couples) {
        // Arrange
        let mut player = alone_in(&mut street);
        player.partner = String::new();
        stand_at(&mut player, person.steps[0]);

        // Act
        let told = talk(&street, &mut player, person.script);

        // Assert
        assert!(told.is_empty(), "{}", person.script);
    }
}

#[test]
fn the_wrong_one_is_told_who_has_to_come() {
    let mut street = Street::with("路人");
    for one in &ONE_OF_TWO {
        // Arrange
        let mut player = alone_in(&mut street);
        with_the_partner(&mut street, &mut player, true);
        the_other_stands_at(&mut street, one.wanted, &first_steps(one));
        make_the_wrong_one(&mut player, one);

        // Act
        let told = talk(&street, &mut player, one.script);

        // Assert
        assert_eq!(told, [one.line], "{:?}", one.wanted);
    }
}

#[test]
fn nobody_is_sent_for_who_has_done_his_part() {
    let mut street = Street::with("路人");
    for one in &ONE_OF_TWO {
        // Arrange
        let mut player = alone_in(&mut street);
        with_the_partner(&mut street, &mut player, true);
        let done: Vec<_> = (one.steps.iter()).map(|(task, _)| (*task, 3)).collect();
        the_other_stands_at(&mut street, one.wanted, &done);
        make_the_wrong_one(&mut player, one);

        // Act
        let told = talk(&street, &mut player, one.script);

        // Assert
        assert!(told.is_empty(), "{} {told:?}", one.script);
    }
}

/// The seller lets him pass, and then has nothing for a man.
#[test]
fn a_man_alone_is_told_by_the_seller_that_it_takes_two() {
    // Arrange
    let mut street = Street::with("路人");
    let mut player = alone_in(&mut street);
    player.gender = Gender::Male;
    stand_at(&mut player, person(SELLER).steps[0]);

    // Act
    let told = talk(&street, &mut player, SELLER);

    // Assert
    assert_eq!(told, [LINE]);
}

#[test]
fn whoever_asks_again_at_once_is_not_told_again() {
    // Arrange
    let mut street = Street::with("路人");
    let mut player = alone_in(&mut street);
    stand_at(&mut player, person(FISHER).steps[0]);
    talk(&street, &mut player, FISHER);

    // Act
    let told = talk(&street, &mut player, FISHER);

    // Assert
    assert!(told.is_empty());
}

#[test]
fn whoever_asks_again_later_is_told_again() {
    // Arrange
    let mut street = Street::with("路人");
    let mut player = alone_in(&mut street);
    stand_at(&mut player, person(FISHER).steps[0]);
    talk(&street, &mut player, FISHER);
    let (at, line) = player.two_person_quest_told.unwrap();
    player.two_person_quest_told = at.checked_sub(PAUSE).map(|at| (at, line));

    // Act
    let told = talk(&street, &mut player, FISHER);

    // Assert
    assert_eq!(told, [LINE]);
}

/// The other one can go while the player still reads.
#[test]
fn a_step_handed_over_without_the_other_one_is_no_silence() {
    // Arrange: a team of three, which is no pair either.
    let mut street = Street::with("路人");
    let mut player = alone_in(&mut street);
    with_the_partner(&mut street, &mut player, true);
    let online = street.online.as_mut().unwrap();
    online.parties[0].members.push("乙".into());
    let rewards: Vec<_> = (street.ir.server_scripts.iter())
        .filter(|script| script.instructions.iter().any(|line| is_call(line, TELL)))
        .map(|script| script.id.clone())
        .collect();
    assert_eq!(rewards.len(), 27);

    for id in rewards {
        if [LEVEL_OF_ANOTHER, LOVE].contains(&id.as_str()) {
            continue;
        }
        player.two_person_quest_told = None;

        // Act
        let (told, _) = street.asking(&mut player, &id);

        // Assert
        assert_eq!(told, [LINE], "{id}");
    }
}

#[test]
fn bai_suzhen_waits_for_two() {
    // Arrange
    let mut street = Street::with("白素贞");
    street.online = Some(source_connections(1, Vec::new()));
    let mut player = hero(Daily::Tokens, 0);
    set_source_log(&mut player, "千年之恋", 31).unwrap();
    let leaf = street.items.new_source_slot("杨柳叶", 1).unwrap();
    crate::inventory::receive_source_item(&mut player.inventory, &street.items, leaf).unwrap();

    // Act
    let (told, _) = street.asking(&mut player, LOVE);

    // Assert
    assert_eq!(told, [LINE]);
}

/// Of all the people of quests, only two who stand nowhere stay silent.
#[test]
fn nobody_else_is_silent() {
    // Arrange
    let street = Street::with("路人");

    // Act
    let silent: Vec<_> = (street.ir.client_scripts.iter())
        .filter(|script| refusals(script).iter().any(|(_, silent)| *silent))
        .map(|script| script.id.as_str())
        .collect();

    // Assert
    assert_eq!(
        silent,
        [r"talk\杭州城\阴阳书生.txt", r"talk\杭州城\风月婆婆.txt"]
    );
}

#[test]
fn each_of_them_sends_for_the_other_one_where_he_leaves_the_wrong_one() {
    // Arrange
    let street = Street::with("路人");

    // Act
    let told = |id: &str| {
        let script = street.ir.script(id).unwrap();
        let lines = script.instructions.iter();
        lines.filter(|line| is_call(line, TELL_WHO)).count()
    };

    // Assert
    for one in &ONE_OF_TWO {
        let places = ONE_OF_TWO.iter().filter(|two| two.script == one.script);
        assert_eq!(told(one.script), places.count(), "{}", one.script);
    }
}
