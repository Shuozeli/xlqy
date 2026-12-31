//! A divorce asks first, and says what is lost.

use super::couple_rewards_tests::pair;
use super::divorce::{AGAIN, DIVORCE, HEARTLESS_FAIRY, LETTER};
use super::event_rewards_tests::{hero, Street};
use super::*;
use crate::daily_limits::Daily;

const COSTS: [&str; 4] = [
    "不再是夫妻",
    "好感归零",
    "结婚戒指和称号都会留着",
    "对方如果不在线",
];

fn married(street: &mut Street) -> PlayerState {
    let mut player = hero(Daily::Tokens, 0);
    pair(street, &mut player, "甲", "");
    player.married = true;
    player.favor = 30_000;
    player
}

fn waters(player: &PlayerState) -> u16 {
    let bag = player.inventory.bag.iter().flatten();
    bag.map(|item| item.quantity).sum()
}

fn told_what_it_costs(told: &[String]) -> bool {
    told.iter()
        .any(|line| COSTS.iter().all(|cost| line.contains(cost)))
}

#[test]
fn the_first_word_costs_nothing_and_the_second_divorces() {
    // Arrange
    let mut street = Street::with("路人");
    let mut player = married(&mut street);
    player.inventory.bag[0] = Some(street.items.new_source_slot("忘情水", 11).unwrap());

    // Act
    let (first, _) = street.asking(&mut player, DIVORCE);
    let after_the_first = (player.married, player.partner.clone(), waters(&player));
    let (second, _) = street.asking(&mut player, DIVORCE);

    // Assert
    assert!(told_what_it_costs(&first), "{first:?}");
    assert!(first.iter().any(|line| line.contains("11碗忘情水")));
    assert_eq!(after_the_first, (true, "甲".to_string(), 11));
    assert!(!told_what_it_costs(&second), "{second:?}");
    assert_eq!((player.married, waters(&player)), (false, 0));
    assert_eq!((player.partner.as_str(), player.favor), ("", 0));
}

#[test]
fn a_second_word_too_late_is_a_first_one() {
    // Arrange
    let mut street = Street::with("路人");
    let mut player = married(&mut street);
    player.inventory.bag[0] = Some(street.items.new_source_slot("忘情水", 11).unwrap());
    player.divorce_warned = Instant::now().checked_sub(AGAIN * 2);

    // Act
    let (told, _) = street.asking(&mut player, DIVORCE);

    // Assert
    assert!(told_what_it_costs(&told), "{told:?}");
    assert_eq!((player.married, waters(&player)), (true, 11));
}

#[test]
fn whoever_has_too_few_waters_hears_only_that() {
    // Arrange
    let mut street = Street::with("路人");
    let mut player = married(&mut street);
    player.inventory.bag[0] = Some(street.items.new_source_slot("忘情水", 10).unwrap());

    // Act
    let (told, _) = street.asking(&mut player, DIVORCE);

    // Assert
    assert!(!told_what_it_costs(&told), "{told:?}");
    assert_eq!(player.divorce_warned, None);
}

#[test]
fn a_letter_is_used_the_second_time() {
    // Arrange
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut street = Street::with("路人");
    let mut player = married(&mut street);
    let letter = street.items.new_slot("休书", 1).unwrap();
    player.inventory.bag[0] = Some(letter.clone());
    let script = street.ir.script(LETTER).unwrap();
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 0,
        selected_item: letter,
        script_file: script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let use_it = |player: &mut PlayerState| {
        let mut session = TaskDialogueSession::new_item_script(script, player, &intent).unwrap();
        let runtime = TaskRuntime {
            items: Some(&street.items),
            skills: Some(&skills),
            ir: Some(&street.ir),
            online_players: street.online.as_ref(),
            ..TaskRuntime::default()
        };
        let advance = session.start_inner(player, runtime).unwrap();
        (advance.effects.system_messages, waters(player))
    };

    // Act
    let (first, left) = use_it(&mut player);
    let still_married = player.married;
    let (_, left_at_last) = use_it(&mut player);

    // Assert
    assert!(told_what_it_costs(&first), "{first:?}");
    assert_eq!((still_married, left), (true, 1));
    assert_eq!((player.married, left_at_last), (false, 0));
}

#[test]
fn the_fairy_says_what_is_lost_before_she_asks() {
    // Arrange
    let street = Street::with("路人");

    // Act
    let script = street.ir.script(HEARTLESS_FAIRY).unwrap();
    let lines = &script.instructions;
    let sure = lines
        .iter()
        .position(|line| line.text.contains("你确定要解除夫妻关系吗"));
    let before = &lines[sure.unwrap() - 1].text;

    // Assert
    assert!(COSTS.iter().all(|cost| before.contains(cost)), "{before}");
    assert!(before.contains("绝情丹会用掉11颗"), "{before}");
}
