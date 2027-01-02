//! Tasks that a character may be in the middle of: what the people ask for is
//! what they look at and take, and each of them pays once.

use super::couple_rewards_tests::pair;
use super::event_rewards_tests::{hero, Street};
use super::source_line_repairs_tests::{FILIAL, ROSES, SURPRISE};
use super::*;
use crate::daily_limits::Daily;
use crate::task_state::{set_source_log, set_source_var, source_log};

struct Paid {
    script: &'static str,
    log: &'static str,
    wanted: &'static [(&'static str, u16)],
}

const PAID: [Paid; 5] = [
    Paid {
        script: r"task\杭州城\金石先生奖励.txt",
        log: "金石先生",
        wanted: &[("明目草", 5)],
    },
    Paid {
        script: r"task\杭州城\鸿蒙老人的奖励.txt",
        log: "鸿蒙老人",
        wanted: &[("紫缨葫芦", 1), ("三七", 10), ("甘草", 10), ("山泉水", 5)],
    },
    Paid {
        script: r"task\杭州城\归还金河图.txt",
        log: "归还金河图",
        wanted: &[("金河图", 1)],
    },
    Paid {
        script: r"task\杭州城\帮助王难姑奖励.txt",
        log: "帮助王难姑",
        wanted: &[("金雀灵甲", 1)],
    },
    Paid {
        script: SURPRISE,
        log: "意外之喜",
        wanted: &[("芥草须", 10), ("莆根叶", 10), ("破碗", 1), ("翠松石", 1)],
    },
];

const ALL_ROSES: [(&str, u16); 5] = [
    ("红玫瑰", 25),
    ("白玫瑰", 15),
    ("蓝玫瑰", 25),
    ("黑玫瑰", 9),
    ("紫玫瑰", 25),
];

/// `player` gets `things`, and nothing else is in the bag.
fn bring(street: &Street, player: &mut PlayerState, things: &[(&str, u16)]) {
    player.inventory = Inventory::default();
    for (name, units) in things {
        let item = street.items.new_source_slot(name, *units).expect(name);
        crate::inventory::receive_source_item(&mut player.inventory, &street.items, item)
            .expect(name);
    }
}

fn carried(player: &PlayerState) -> Vec<(String, u16)> {
    let bag = player.inventory.bag.iter().flatten();
    bag.map(|item| (item.name.clone(), item.quantity)).collect()
}

/// A character with `roses`, who stands in the middle of 一往情深.
fn with_roses(street: &mut Street, roses: &[(&str, u16)]) -> PlayerState {
    let mut player = hero(Daily::Tokens, 0);
    pair(street, &mut player, "甲", "一往情深");
    set_source_log(&mut player, "一往情深", 1).unwrap();
    set_source_var(&mut player, "一往情深", 1).unwrap();
    bring(street, &mut player, roses);
    player
}

#[test]
fn whoever_was_in_the_middle_is_paid_once() {
    let street = Street::with("路人");
    for quest in PAID {
        // Arrange
        let mut player = hero(Daily::Tokens, 0);
        set_source_var(&mut player, quest.log, 1).unwrap();
        bring(&street, &mut player, quest.wanted);
        let exp = player.exp;

        // Act
        street.asking(&mut player, quest.script);

        // Assert
        assert_eq!(source_log(&player, quest.log), 1, "{}", quest.log);
        assert!(player.exp > exp, "{}", quest.log);
        let left = carried(&player);
        for (name, _) in quest.wanted {
            assert!(left.iter().all(|(kept, _)| kept != name), "{left:?}");
        }
    }
}

#[test]
fn a_second_time_nobody_pays_and_nobody_takes() {
    let street = Street::with("路人");
    for quest in PAID {
        // Arrange
        let mut player = hero(Daily::Tokens, 0);
        bring(&street, &mut player, quest.wanted);
        street.asking(&mut player, quest.script);
        bring(&street, &mut player, quest.wanted);
        let had = carried(&player);
        let before = (player.gold, player.exp, player.fame);

        // Act
        street.asking(&mut player, quest.script);

        // Assert
        assert_eq!(carried(&player), had, "{}", quest.log);
        let after = (player.gold, player.exp, player.fame);
        assert_eq!(after, before, "{}", quest.log);
    }
}

#[test]
fn a_missing_colour_keeps_all_the_roses() {
    for missing in 0..ALL_ROSES.len() {
        // Arrange
        let mut street = Street::with("路人");
        let mut roses = ALL_ROSES;
        roses[missing].1 -= 1;
        let mut player = with_roses(&mut street, &roses);
        let had = carried(&player);

        // Act
        street.asking(&mut player, ROSES);

        // Assert
        assert_eq!(carried(&player), had, "{}", ALL_ROSES[missing].0);
        assert_eq!(player.task_vars["一往情深"], 1);
    }
}

#[test]
fn whoever_finds_the_other_colours_goes_on() {
    // Arrange
    let mut street = Street::with("路人");
    let mut player = with_roses(&mut street, &ALL_ROSES[..1]);
    street.asking(&mut player, ROSES);
    bring(&street, &mut player, &ALL_ROSES);

    // Act
    street.asking(&mut player, ROSES);

    // Assert
    assert!(carried(&player).is_empty());
    assert_eq!(player.task_vars["一往情深"], 2);
}

/// The dragon king used to take this one.
#[test]
fn whoever_brought_the_salt_stone_keeps_it_and_the_task() {
    // Arrange
    let street = Street::with("太湖龙王");
    let mut player = hero(Daily::Tokens, 0);
    set_source_log(&mut player, "孝感动天", 68).unwrap();
    bring(&street, &mut player, &[("盐石", 1)]);

    // Act
    street.asking(&mut player, FILIAL);

    // Assert
    assert_eq!(carried(&player), [("盐石".to_string(), 1)]);
    assert_eq!(source_log(&player, "孝感动天"), 68);
}
