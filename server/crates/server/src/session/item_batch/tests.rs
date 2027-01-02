//! 批量使用 through the real authenticated command path, with the selected
//! item scripts, item catalogue and drop tables.

use super::*;
use crate::session::main_story_driver_tests::{Seed, Story};

const GIVER: &str = "批量使用";

async fn story(items: &[(&str, u16)]) -> Story {
    Story::new(
        GIVER,
        Seed {
            items,
            ..Seed::default()
        },
    )
    .await
}

/// Use `quantity` of the stack in bag slot 0.
async fn use_many(story: &mut Story, quantity: u16) -> Vec<S2cMsg> {
    story
        .send(C2sMsg::UseItemMany {
            container: ItemContainer::Bag,
            slot: 0,
            quantity,
        })
        .await
}

fn results(frames: &[S2cMsg]) -> Vec<(ActionResultKind, String, u32, String)> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            S2cMsg::ActionResult {
                kind: ActionKind::ItemUse,
                result,
                item_name,
                quantity,
                reason,
                ..
            } => Some((*result, item_name.clone(), *quantity, reason.clone())),
            _ => None,
        })
        .collect()
}

fn lines(frames: &[S2cMsg]) -> Vec<&str> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn left(story: &Story) -> u16 {
    story.player.inventory.bag[0]
        .as_ref()
        .map_or(0, |item| item.quantity)
}

#[tokio::test]
async fn several_pills_are_used_in_one_command_with_one_result() {
    // Arrange
    let mut story = story(&[("元神丹", 5)]).await;
    let numen = story.player.numen;

    // Act
    let frames = use_many(&mut story, 3).await;

    // Assert
    assert_eq!(
        results(&frames),
        [(
            ActionResultKind::Accepted,
            "元神丹".into(),
            3,
            String::new()
        )]
    );
    assert_eq!((left(&story), story.player.numen - numen), (2, 30_000));
    assert!(lines(&frames).contains(&"批量使用了3个元神丹"));
    let inventories = frames
        .iter()
        .filter(|frame| matches!(frame, S2cMsg::Inventory { .. }))
        .count();
    let attributes = frames
        .iter()
        .filter(|frame| matches!(frame, S2cMsg::AttrUpdate { .. }))
        .count();
    assert_eq!((inventories, attributes), (1, 1));
}

#[tokio::test]
async fn asking_for_more_than_the_stack_uses_the_whole_stack() {
    // Arrange
    let mut story = story(&[("声望丹", 4)]).await;
    let fame = story.player.fame;

    // Act
    let frames = use_many(&mut story, 9_999).await;

    // Assert
    assert_eq!(results(&frames)[0].2, 4);
    assert_eq!((left(&story), story.player.fame - fame), (0, 4));
}

#[tokio::test]
async fn experience_pills_stop_at_the_level_cap_and_the_rest_stay() {
    // Arrange
    let mut story = story(&[("经验丹", 50)]).await;

    // Act
    let frames = use_many(&mut story, 50).await;

    // Assert
    let used = results(&frames)[0].2;
    let cap = xlqy3_shared::formulas::source_top_level(story.player.asc_class);
    assert_eq!(story.player.level, cap);
    assert!((1..50).contains(&used), "used {used}");
    assert_eq!(u32::from(left(&story)), 50 - used);
    assert!(lines(&frames).contains(&crate::task_ir::exp_pill::AT_CAP_MESSAGE));
    assert_eq!(results(&frames).len(), 1);
}

#[tokio::test]
async fn experience_pills_refuse_third_ascension_and_keep_whole_stack() {
    // Arrange
    let mut story = story(&[("经验丹", 3)]).await;
    story.player.asc_class = xlqy3_shared::models::AscClass::Third;
    story.player.level = 60;
    let exp_before = story.player.exp;

    // Act
    let frames = use_many(&mut story, 3).await;

    // Assert
    assert_eq!(left(&story), 3);
    assert_eq!((story.player.level, story.player.exp), (60, exp_before));
    assert!(lines(&frames).contains(&crate::task_ir::exp_pill::ASCENSION_LIMIT_MESSAGE));
    assert_eq!(results(&frames).len(), 1);
    assert_eq!(results(&frames)[0].0, ActionResultKind::Rejected);
    assert_eq!(
        results(&frames)[0].3,
        crate::task_ir::exp_pill::ASCENSION_LIMIT_REASON
    );
}

#[tokio::test]
async fn opened_packages_land_in_the_bag_with_one_line_each() {
    // Arrange
    let mut story = story(&[("初级药包", 60)]).await;

    // Act
    let frames = use_many(&mut story, 40).await;

    // Assert: a 药包 roll can also find nothing, never more than one item.
    assert_eq!((results(&frames)[0].2, left(&story)), (40, 20));
    let received: u32 = story
        .player
        .inventory
        .bag
        .iter()
        .skip(1)
        .flatten()
        .map(|item| u32::from(item.quantity))
        .sum();
    assert!((1..=400).contains(&received), "received {received}");
    // One 你得到了 line per item, not one per package.
    let received_kinds = story.player.inventory.bag.iter().skip(1).flatten().count();
    let received_lines: Vec<&str> = frames
        .iter()
        .filter_map(|frame| match frame {
            S2cMsg::ItemReceived { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(received_lines.len(), received_kinds, "{received_lines:?}");
}

#[tokio::test]
async fn a_full_bag_stops_the_batch_before_items_pile_up() {
    // Arrange: every other slot holds a dated stack nothing can merge into.
    let mut story = story(&[("初级药包", 60)]).await;
    let filler = story.player.inventory.bag[0].clone().unwrap();
    for (index, slot) in story.player.inventory.bag.iter_mut().enumerate().skip(1) {
        let mut item = filler.clone();
        item.source_instance_id = 0;
        item.quantity = 1;
        item.expires_at_day = 90_000 + index as i32;
        *slot = Some(item);
    }
    story.player.inventory.normalize_source_item_order();

    // Act
    let frames = use_many(&mut story, 60).await;

    // Assert
    assert!(story.player.inventory.cursor.is_some());
    assert!(story.player.inventory.pending_pick_items.is_empty());
    assert!(left(&story) > 0);
    assert!(lines(&frames).contains(&"背包已满，批量使用已停止"));
}

#[tokio::test]
async fn items_that_travel_open_windows_or_are_worn_are_refused_whole() {
    for name in ["回城符", "七星符", "仙侣风云榜", "土地卷轴", "符纸"] {
        // Arrange
        let mut story = story(&[(name, 6)]).await;
        let place = (story.player.map.clone(), story.player.x, story.player.y);

        // Act
        let frames = use_many(&mut story, 3).await;

        // Assert
        assert_eq!(
            results(&frames),
            [(
                ActionResultKind::Rejected,
                name.into(),
                0,
                "item-not-batchable".into()
            )]
        );
        assert_eq!(left(&story), 6, "{name}");
        assert_eq!(
            (story.player.map.clone(), story.player.x, story.player.y),
            place
        );
    }
}

#[tokio::test]
async fn food_adds_up_and_the_cooldown_still_separates_commands() {
    // Arrange
    let mut story = story(&[("小还丹", 20)]).await;

    // Act
    let first = use_many(&mut story, 1 + 4).await;
    let per_use = story.player.effects.food_total[0] / 5;
    let second = use_many(&mut story, 5).await;

    // Assert
    assert_eq!(results(&first)[0].2, 5);
    assert!(per_use > 0);
    assert_eq!(results(&second)[0].3, "item-cooldown");
    assert_eq!(left(&story), 15);
}

#[tokio::test]
async fn the_largest_batch_is_a_short_turn() {
    // The fastest of a few, since one can share its core with other tests or
    // run on a slow core. The pill has a cooldown: each has its own story.
    let limit = std::time::Duration::from_millis(150);
    let mut took = std::time::Duration::MAX;
    for _ in 0..10 {
        took = took.min(largest_batch().await);
        if took < limit {
            break;
        }
    }

    // About 27 ms alone.
    assert!(took < limit, "{took:?}");
}

/// How long the largest batch takes.
async fn largest_batch() -> std::time::Duration {
    // Arrange: the game thread serves nobody else during a command.
    // A full server, since every script sees who is online.
    let mut story = story(&[("元神丹", 9_999)]).await;
    {
        let mut world = story.world.lease().await;
        for index in 0..100 {
            let mut other = story.player.clone();
            other.name = format!("路人{index}");
            world.online.insert(other.name.clone(), other);
        }
    }
    let started = std::time::Instant::now();

    // Act
    let frames = use_many(&mut story, 9_999).await;

    // Assert
    let took = started.elapsed();
    assert_eq!(results(&frames)[0].2, u32::from(MAX_USES));
    took
}

#[tokio::test]
async fn items_with_their_own_use_rule_are_refused_whole() {
    for item in ["免死丹", "秘境卷轴"] {
        // Arrange
        let mut story = story(&[(item, 5)]).await;

        // Act
        let frames = use_many(&mut story, 5).await;

        // Assert
        assert_eq!(results(&frames)[0].0, ActionResultKind::Rejected, "{item}");
        assert_eq!(left(&story), 5, "{item}");
    }
}
