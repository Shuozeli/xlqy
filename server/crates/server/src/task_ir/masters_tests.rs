//! 拜师 and 出师: both are asked by name, and the reward has its limits.

use super::couple_consent_tests::{consent, talk, the_other_said};
use super::couple_rewards_tests::pair;
use super::event_rewards_tests::{hero, Street};
use super::masters::{BECOME, HERMIT, RELEASE};
use super::*;
use crate::daily_limits::Daily;
use crate::task_state::source_value;
use xlqy3_shared::models::{AscClass, CouplePurpose};

const OTHER: &str = "甲";
const BECOME_PAIR: &str = "1.我们准备结为师徒";
const PART: &str = "2.我们准备完成出师";
const YES: &str = "1.是的我愿意";
const NO: &str = "2.我还要考虑考虑";

/// A team of `player`, who has `level`, and somebody of `others_level`.
fn team(level: u8, others_level: u8) -> (Street, PlayerState) {
    let mut player = hero(Daily::Tokens, 0);
    player.asc_class = AscClass::Mortal;
    player.level = level;
    player.gold = 0;
    let mut street = Street::with("天一居士");
    pair(&mut street, &mut player, OTHER, "");
    player.partner.clear();
    let online = street.online.as_mut().unwrap();
    online.client_players = Some(vec![crate::world::SourceClientPlayerSnapshot {
        name: OTHER.into(),
        gender: 1,
        level: others_level,
        profession: 0,
        asc_class: 0,
    }]);
    let other = &mut online.player_list.players[0];
    other.partner.clear();
    other.level = others_level;
    (street, player)
}

/// A master with an apprentice who may go; both have agreed to it.
fn about_to_part() -> (Street, PlayerState) {
    let (mut street, mut player) = team(50, 30);
    player.prentice = OTHER.into();
    street.online.as_mut().unwrap().player_list.players[0].master = player.name.clone();
    both_agree(&mut street, &mut player, CouplePurpose::Release);
    (street, player)
}

fn both_agree(street: &mut Street, player: &mut PlayerState, purpose: CouplePurpose) {
    player.couple_consent = Some(consent(OTHER, purpose, Duration::ZERO));
    the_other_said(street, Some(consent(&player.name, purpose, Duration::ZERO)));
}

/// What `player` has of the reward.
fn riches(player: &PlayerState) -> (i64, u64, i32, i32) {
    (player.exp, player.gold, player.fame, player.numen)
}

fn pays_the_apprentice(actions: &[TaskWorldAction]) -> bool {
    actions.iter().any(|action| {
        matches!(action, TaskWorldAction::RemoteTeammateMutation(intent)
            if matches!(intent.mutation, TaskTeammateMutation::PayApprentice { .. }))
    })
}

#[test]
fn both_are_asked_by_name() {
    for (level, others_level, choice, question) in [
        (15, 50, BECOME_PAIR, "你真的愿意拜『甲』为师吗？"),
        (50, 15, BECOME_PAIR, "你真的愿意收『甲』为徒吗？"),
        (30, 50, PART, "你真的愿意离开师傅『甲』出师了吗？"),
        (50, 30, PART, "你真的愿意让徒弟『甲』出师了吗？"),
    ] {
        // Arrange
        let (street, mut player) = team(level, others_level);
        if choice == PART {
            let is_master = level > others_level;
            let bound = if is_master {
                &mut player.prentice
            } else {
                &mut player.master
            };
            *bound = OTHER.into();
        }

        // Act
        let asked = talk(&street, &mut player, HERMIT, &[choice]);
        let no = talk(&street, &mut player, HERMIT, &[choice, NO]);
        let refused = player.couple_consent.clone();
        let yes = talk(&street, &mut player, HERMIT, &[choice, YES]);

        // Assert
        assert_eq!(asked.said.last().unwrap(), question);
        assert!(no.others.is_empty(), "{:?}", no.others);
        assert!(refused.is_some_and(|answer| answer.agreed.is_none()));
        assert_eq!(yes.others[0].0, OTHER);
        assert!(yes.others[0].1.contains("正在等您答复"), "{:?}", yes.others);
        let last = yes.said.last().unwrap();
        assert!(!last.contains("现在我宣布"), "{last}");
    }
}

#[test]
fn whoever_cannot_be_a_pair_hears_why_before_any_question() {
    let nothing = |_: &mut PlayerState, _: &mut Street| ();
    let has_master = |player: &mut PlayerState, _: &mut Street| player.master = "乙".into();
    let other_has_apprentice = |_: &mut PlayerState, street: &mut Street| {
        street.online.as_mut().unwrap().player_list.players[0].prentice = "乙".into();
    };
    type Change = fn(&mut PlayerState, &mut Street);
    let cases: [(u8, u8, Change, &str); 6] = [
        (50, 50, nothing, "『甲』已经超过20级，不能再拜师了。"),
        (50, 21, nothing, "『甲』已经超过20级，不能再拜师了。"),
        (50, 15, has_master, "你自己还有师傅，要先出师才能收徒弟。"),
        (50, 15, other_has_apprentice, "『甲』自己有徒弟，不能拜师。"),
        (15, 29, nothing, "『甲』还没有到30级，不能收徒弟。"),
        (20, 50, other_has_apprentice, "『甲』已经有徒弟了。"),
    ];
    for (level, others_level, change, why) in cases {
        // Arrange
        let (mut street, mut player) = team(level, others_level);
        change(&mut player, &mut street);

        // Act
        let talk = talk(&street, &mut player, HERMIT, &[BECOME_PAIR, YES]);

        // Assert
        assert_eq!(talk.said.last().unwrap(), why);
        assert_eq!(player.couple_consent, None);
        assert!(talk.others.is_empty(), "{:?}", talk.others);
    }
}

#[test]
fn the_master_goes_on_once_both_have_agreed() {
    for (others_level, choice, purpose) in [
        (15, BECOME_PAIR, CouplePurpose::Apprentice),
        (30, PART, CouplePurpose::Release),
    ] {
        // Arrange
        let (mut street, mut player) = team(50, others_level);
        if choice == PART {
            player.prentice = OTHER.into();
        }
        let theirs = consent(&player.name, purpose, Duration::ZERO);
        the_other_said(&mut street, Some(theirs));

        // Act
        let talk = talk(&street, &mut player, HERMIT, &[choice, YES]);

        // Assert
        let last = talk.said.last().unwrap();
        assert!(last.contains("现在我宣布"), "{last}");
        assert!(talk.told[0].contains("你们两位都答应"), "{:?}", talk.told);
    }
}

#[test]
fn nobody_gets_or_loses_a_master_without_both_answers() {
    for agreed in [true, false] {
        // Arrange
        let (mut street, mut player) = team(50, 15);
        let (parting, mut master) = about_to_part();
        if agreed {
            both_agree(&mut street, &mut player, CouplePurpose::Apprentice);
        } else {
            master.couple_consent = None;
        }

        // Act
        let (told, _) = street.asking(&mut player, BECOME);
        let (told_at_the_end, _) = parting.asking(&mut master, RELEASE);

        // Assert
        assert_eq!(player.prentice == OTHER, agreed, "{told:?}");
        assert_eq!(master.prentice.is_empty(), agreed, "{told_at_the_end:?}");
        // What they agreed to is done: the next time both are asked anew.
        assert_eq!(player.couple_consent, None);
        assert_eq!(master.couple_consent, None);
        for told in [told, told_at_the_end] {
            let refused = told.iter().any(|line| line.contains("对方还没有答应"));
            assert_eq!(refused, !agreed, "{told:?}");
        }
    }
}

#[test]
fn a_master_is_paid_once_a_week() {
    // Arrange
    let (street, mut player) = about_to_part();

    // Act
    let (first, actions) = street.ask(&mut player, RELEASE);
    let after_one = riches(&player);
    player.prentice = OTHER.into();
    player.couple_consent = about_to_part().1.couple_consent;
    let question = talk(&street, &mut player, HERMIT, &[PART]).said;
    let (second, _) = street.ask(&mut player, RELEASE);
    let after_two = riches(&player);
    // As if the first had been a week ago.
    let week = source_value(&player, "MasterRewards", "MasterWeek");
    crate::task_state::set_source_value(&mut player, "MasterRewards", "MasterWeek", week - 7)
        .unwrap();
    player.prentice = OTHER.into();
    player.couple_consent = about_to_part().1.couple_consent;
    street.ask(&mut player, RELEASE);

    // Assert
    assert_eq!(after_one, (100_000, 1_000, 1, 0));
    assert!(first.iter().any(|line| line.contains("您得到出师奖励")));
    assert!(pays_the_apprentice(&actions));
    assert_eq!(after_two, after_one);
    assert!(second.iter().any(|line| line.contains("您这周已经领过了")));
    assert!(!question.is_empty());
    assert_eq!(riches(&player), (200_000, 2_000, 2, 0));
}

#[test]
fn an_apprentice_is_paid_once_in_its_life() {
    // Arrange
    let (mut street, mut player) = about_to_part();
    let reward = ReleaseReward {
        exp: 100_000,
        gold: 1_000,
        fame: 1,
    };
    let mut pupil = team(30, 50).1;

    // Act
    let first = reward.pay_apprentice(&mut pupil).unwrap();
    let after_one = riches(&pupil);
    couple_rewards::forget_tasks(&mut pupil).unwrap();
    let second = reward.pay_apprentice(&mut pupil).unwrap();
    let other = &mut street.online.as_mut().unwrap().player_list.players[0];
    other.teammate_query.had_apprentice_reward = had_apprentice_reward(&pupil);
    let (told, actions) = street.ask(&mut player, RELEASE);

    // Assert
    assert_eq!((first.is_some(), second), (true, None));
    assert_eq!(after_one, (100_000, 1_000, 1, 0));
    assert_eq!(riches(&pupil), after_one);
    assert!(!pays_the_apprentice(&actions));
    // The master has its own reward, and the other one hears why it has none.
    assert!(told.iter().any(|line| line.contains("您得到出师奖励")));
    assert!(actions.iter().any(|action| matches!(action,
        TaskWorldAction::TellPlayer { name, text } if name == OTHER && text.contains("只有一次"))));
}

#[test]
fn the_experience_never_turns_into_numen() {
    // Arrange: at the level cap, and just below it.
    for level in [60, 59] {
        let (street, mut player) = about_to_part();
        player.level = level;
        player.exp = i64::from(level).pow(4) - 1;
        let welfare = player.welfare.clone();

        // Act
        street.ask(&mut player, RELEASE);

        // Assert
        assert_eq!((player.level, player.numen), (60, 0));
        assert_eq!(player.welfare, welfare);
        assert_eq!((player.gold, player.fame), (1_000, 1));
    }
}

#[test]
fn whoever_gets_nothing_hears_it_with_the_question() {
    // Arrange
    let (street, mut pupil) = team(30, 50);
    pupil.master = OTHER.into();
    let reward = ReleaseReward {
        exp: 1,
        gold: 1,
        fame: 1,
    };
    reward.pay_apprentice(&mut pupil).unwrap();

    // Act
    let said = talk(&street, &mut pupil, HERMIT, &[PART]).said;

    // Assert
    let question = said.last().unwrap();
    assert!(question.contains("这次没有奖励"), "{question}");
}
