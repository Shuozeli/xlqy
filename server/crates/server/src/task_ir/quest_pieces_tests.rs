//! The things of a task that are replaced.

use super::event_rewards_tests::{hero, Street};
use super::quest_pieces::{QuestPiece, QUEST_PIECES};
use super::*;
use crate::daily_limits::Daily;
use crate::task_state::{set_source_log, set_source_var};
use xlqy3_shared::v3::bag::V3InfiniteBag;

/// A character that lost `piece` in the middle of its task.
fn without(piece: &QuestPiece) -> PlayerState {
    let mut player = hero(Daily::Tokens, 0);
    let (task, step) = piece.got;
    set_source_log(&mut player, task, step).unwrap();
    player
}

fn pieces(player: &PlayerState, piece: &QuestPiece) -> Vec<(u16, bool)> {
    let bag = player.inventory.bag.iter().flatten();
    bag.filter(|item| item.name == piece.name)
        .map(|item| (item.quantity, item.bound))
        .collect()
}

#[test]
fn whoever_lost_the_thing_gets_a_bound_one() {
    let street = Street::with("路人");
    for piece in QUEST_PIECES {
        // Arrange
        let mut player = without(&piece);

        // Act
        street.asking(&mut player, piece.script);

        // Assert
        assert_eq!(pieces(&player, &piece), [(1, true)], "{}", piece.name);
    }
}

#[test]
fn nobody_gets_the_same_thing_twice_on_one_day() {
    let street = Street::with("路人");
    for piece in QUEST_PIECES {
        // Arrange
        let mut player = without(&piece);
        street.asking(&mut player, piece.script);
        player.inventory = Inventory::default();

        // Act
        let (told, _) = street.asking(&mut player, piece.script);

        // Assert
        assert!(pieces(&player, &piece).is_empty(), "{}", piece.name);
        assert_eq!(
            told,
            [format!("{}今天已经补过一次，请明日再来", piece.name)]
        );
    }
}

#[test]
fn the_next_day_brings_another_one() {
    // Arrange
    let street = Street::with("路人");
    let piece = &QUEST_PIECES[1];
    let mut player = without(piece);
    street.asking(&mut player, piece.script);
    player.inventory = Inventory::default();
    player.task_state.source_values.remove("Day");

    // Act
    street.asking(&mut player, piece.script);

    // Assert
    assert_eq!(pieces(&player, piece), [(1, true)]);
}

#[test]
fn one_kind_a_day_leaves_the_other_kinds() {
    // Arrange
    let street = Street::with("路人");
    let (bowl, stone) = (&QUEST_PIECES[1], &QUEST_PIECES[2]);
    let mut player = without(bowl);
    set_source_log(&mut player, stone.got.0, stone.got.1).unwrap();
    street.asking(&mut player, bowl.script);

    // Act
    street.asking(&mut player, stone.script);

    // Assert
    assert_eq!(pieces(&player, bowl), [(1, true)]);
    assert_eq!(pieces(&player, stone), [(1, true)]);
}

#[test]
fn whoever_keeps_one_elsewhere_gets_none() {
    type Keep = fn(&mut PlayerState, ItemSlot);
    let elsewhere: [(&str, Keep); 4] = [
        ("storage", |player, item| {
            player.inventory.store[0] = Some(item)
        }),
        ("quick bar", |player, item| {
            player.inventory.quick[0] = Some(item)
        }),
        ("cursor", |player, item| {
            player.inventory.cursor = Some(item)
        }),
        ("other bag", |player, item| {
            let mut bag = V3InfiniteBag::default();
            bag.add_item(&item.name, 0, 1, false, Vec::new());
            player.end_step(Some(&bag.into()));
        }),
    ];
    let street = Street::with("路人");
    for piece in QUEST_PIECES {
        for (place, keep) in elsewhere {
            // Arrange
            let mut player = without(&piece);
            keep(
                &mut player,
                street.items.new_source_slot(piece.name, 1).unwrap(),
            );

            // Act
            let (told, _) = street.asking(&mut player, piece.script);

            // Assert
            assert!(pieces(&player, &piece).is_empty(), "{} {place}", piece.name);
            assert!(told[0].starts_with(&format!("您已经有{}了", piece.name)));
        }
    }
}

#[test]
fn the_thing_comes_only_while_the_task_needs_it() {
    let street = Street::with("路人");
    for piece in QUEST_PIECES {
        for (task, step) in [(piece.got.0, piece.got.1 - 1), piece.handed_in] {
            // Arrange
            let mut player = without(&piece);
            set_source_log(&mut player, task, step).unwrap();

            // Act
            street.asking(&mut player, piece.script);

            // Assert
            assert!(pieces(&player, &piece).is_empty(), "{} {task}", piece.name);
        }
    }
}

/// 鲁班 has drunk it, and his task is not finished yet.
#[test]
fn the_wine_is_not_replaced_once_it_is_drunk() {
    // Arrange
    let street = Street::with("路人");
    let wine = (QUEST_PIECES.iter())
        .find(|piece| piece.name == "雪里烧")
        .unwrap();
    let mut player = without(wine);
    set_source_var(&mut player, wine.handed_in.0, 1).unwrap();

    // Act
    street.asking(&mut player, wine.script);

    // Assert
    assert!(pieces(&player, wine).is_empty());
}
