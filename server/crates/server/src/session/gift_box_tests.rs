//! 「物品栏空间不足」 of the boxes whose scripts ask `GetItemNum`, through the
//! real command path. The limits in the scripts are for the original 40-slot
//! bag; the bag here has 1000.

use super::*;
use crate::session::main_story_driver_tests::{Seed, Story};
use xlqy3_shared::models::{AscClass, Inventory, ItemSlot};

const NO_ROOM: &str = "物品栏空间不足";

struct GiftBox {
    name: &'static str,
    /// The ascension its script wants.
    class: AscClass,
    /// It opens with this many free slots, and not with one less.
    room: usize,
    gives: &'static [(&'static str, u32)],
}

const BOXES: [GiftBox; 7] = [
    GiftBox {
        name: "月饼礼盒",
        class: AscClass::Mortal,
        room: 2,
        gives: &[("水晶百果月饼", 10), ("松子枣泥月饼", 10)],
    },
    GiftBox {
        name: "强化礼包",
        class: AscClass::Mortal,
        room: 3,
        gives: &[("强化宝石", 100), ("强化灵符", 10), ("强化幸运符", 50)],
    },
    GiftBox {
        name: "循环任务宝盒",
        class: AscClass::Mortal,
        room: 1,
        gives: &[("循环任务令牌", 1)],
    },
    GiftBox {
        name: "帮派冲级礼包",
        class: AscClass::Second,
        room: 9,
        gives: &[("元神丹", 10), ("声望丹", 10)],
    },
    GiftBox {
        name: "飞升礼包",
        class: AscClass::Second,
        room: 9,
        gives: &[
            ("随机传送符", 100),
            ("五行传送符", 100),
            ("五行定位符", 10),
            ("奇门遁甲符", 100),
            ("回城符", 100),
            ("逆回城符", 100),
        ],
    },
    GiftBox {
        name: "三次飞升礼包",
        class: AscClass::Third,
        room: 9,
        gives: &[("钢体丹", 1), ("强命丹", 1), ("嗜血丹", 1), ("聚力丹", 1)],
    },
    GiftBox {
        name: "四次飞升礼包",
        class: AscClass::Fourth,
        room: 3,
        gives: &[("强化宝石", 300), ("四世开源卷轴", 1), ("启世轮回卷轴", 1)],
    },
];

const MOONCAKES: [&str; 2] = ["水晶百果月饼", "松子枣泥月饼"];
const MOONCAKE_ROOM: usize = 5;

/// `quantity` of `name` in slot 0 and exactly `free` empty slots; the others
/// hold dated pills nothing can join.
async fn holding(name: &str, quantity: u16, class: AscClass, free: usize) -> Story {
    let mut story = Story::new(
        "礼盒",
        Seed {
            items: &[(name, quantity), ("小还丹", 1)],
            ..Seed::default()
        },
    )
    .await;
    story.player.asc_class = class;
    let inventory = &mut story.player.inventory;
    let pill = inventory.bag[1].take().expect("filler");
    let filled = inventory.bag.len() - free;
    for (index, slot) in inventory.bag.iter_mut().enumerate().take(filled).skip(1) {
        let mut item = pill.clone();
        item.source_instance_id = 0;
        item.expires_at_day = 90_000 + index as i32;
        *slot = Some(item);
    }
    inventory.normalize_source_item_order();
    story
}

async fn open(story: &mut Story) -> Vec<S2cMsg> {
    story
        .send(C2sMsg::UseItem {
            container: ItemContainer::Bag,
            slot: 0,
        })
        .await
}

fn says_no_room(frames: &[S2cMsg]) -> bool {
    frames
        .iter()
        .any(|frame| matches!(frame, S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text == NO_ROOM))
}

fn in_bag(story: &Story, name: &str) -> u32 {
    let items = story.player.inventory.bag.iter().flatten();
    items
        .filter(|item| item.name == name)
        .map(|item| u32::from(item.quantity))
        .sum()
}

/// Nothing waits on the cursor or behind it.
fn nothing_overflowed(inventory: &Inventory) -> bool {
    inventory.cursor.is_none() && inventory.pending_pick_items.is_empty()
}

/// What opening a box can change, beside its presentation.
fn holdings(story: &Story) -> (Vec<Option<ItemSlot>>, [i64; 4]) {
    let player = &story.player;
    (
        player.inventory.bag.to_vec(),
        [
            player.exp,
            i64::from(player.numen),
            player.gold as i64,
            i64::from(player.fame),
        ],
    )
}

async fn opens_with(gift: &GiftBox, free: usize) {
    // Arrange
    let mut story = holding(gift.name, 1, gift.class, free).await;

    // Act
    let frames = open(&mut story).await;

    // Assert
    let name = gift.name;
    assert!(!says_no_room(&frames), "{name} with {free} free slots");
    assert_eq!(in_bag(&story, name), 0, "{name} is used up");
    for (item, quantity) in gift.gives {
        assert_eq!(in_bag(&story, item), *quantity, "{name}: {item}");
    }
    assert!(nothing_overflowed(&story.player.inventory), "{name}");
}

#[tokio::test]
async fn every_box_opens_with_more_than_a_hundred_items_in_the_bag() {
    for gift in &BOXES {
        opens_with(gift, 80).await;
    }
}

#[tokio::test]
async fn every_box_opens_with_just_enough_room_and_everything_arrives() {
    for gift in &BOXES {
        opens_with(gift, gift.room).await;
    }
}

#[tokio::test]
async fn one_free_slot_less_leaves_every_box_and_the_character_as_they_were() {
    for gift in &BOXES {
        // Arrange
        let mut story = holding(gift.name, 1, gift.class, gift.room - 1).await;
        let before = holdings(&story);

        // Act
        let frames = open(&mut story).await;

        // Assert
        assert!(says_no_room(&frames), "{}", gift.name);
        assert_eq!(holdings(&story), before, "{}", gift.name);
        assert!(nothing_overflowed(&story.player.inventory), "{}", gift.name);
    }
}

#[tokio::test]
async fn mooncakes_are_eaten_with_more_than_a_hundred_items_and_down_to_five_free_slots() {
    for name in MOONCAKES {
        for free in [80, MOONCAKE_ROOM] {
            // Arrange
            let mut story = holding(name, 3, AscClass::Mortal, free).await;
            let numen = story.player.numen;

            // Act
            let frames = open(&mut story).await;

            // Assert
            assert!(!says_no_room(&frames), "{name} with {free} free slots");
            assert_eq!(in_bag(&story, name), 2, "{name}");
            assert_eq!(story.player.numen - numen, 100, "{name}");
            assert!(nothing_overflowed(&story.player.inventory), "{name}");
        }
    }
}

#[tokio::test]
async fn mooncakes_stay_whole_with_four_free_slots() {
    for name in MOONCAKES {
        // Arrange
        let mut story = holding(name, 3, AscClass::Mortal, MOONCAKE_ROOM - 1).await;
        let before = holdings(&story);

        // Act
        let frames = open(&mut story).await;

        // Assert
        assert!(says_no_room(&frames), "{name}");
        assert_eq!(holdings(&story), before, "{name}");
    }
}

#[tokio::test]
async fn a_batch_of_mooncake_boxes_opens_with_a_hundred_items_in_the_bag() {
    // Arrange
    let mut story = holding("月饼礼盒", 5, AscClass::Mortal, 100).await;

    // Act
    let frames = story
        .send(C2sMsg::UseItemMany {
            container: ItemContainer::Bag,
            slot: 0,
            quantity: 5,
        })
        .await;

    // Assert
    assert!(!says_no_room(&frames));
    assert_eq!(in_bag(&story, "月饼礼盒"), 0);
    assert_eq!(MOONCAKES.map(|name| in_bag(&story, name)), [50, 50]);
}

#[tokio::test]
async fn a_batch_that_runs_out_of_room_keeps_the_unopened_boxes() {
    // Arrange: the first box takes the last two slots.
    let mut story = holding("月饼礼盒", 5, AscClass::Mortal, 2).await;

    // Act
    let frames = story
        .send(C2sMsg::UseItemMany {
            container: ItemContainer::Bag,
            slot: 0,
            quantity: 5,
        })
        .await;

    // Assert
    assert!(says_no_room(&frames));
    assert_eq!(in_bag(&story, "月饼礼盒"), 4);
    assert_eq!(MOONCAKES.map(|name| in_bag(&story, name)), [10, 10]);
    assert!(nothing_overflowed(&story.player.inventory));
}
