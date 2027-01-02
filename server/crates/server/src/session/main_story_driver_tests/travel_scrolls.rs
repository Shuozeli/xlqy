//! 回城卷轴, 随机传送卷轴 and 土地卷轴 through the real command path, with the
//! original scripts of the items.

use std::time::Duration;

use super::*;
use xlqy3_shared::models::{ActionResultKind, ItemContainer};

const TOWN: &str = "回城卷轴";
const RANDOM: &str = "随机传送卷轴";
const LAND: &str = "土地卷轴";
const TALISMAN: &str = "随机传送符";
/// A field where nobody is kept from landing at random, and one where all are.
const FIELD: &str = "仙霞岭";
const TRIAL: &str = "试炼幻境";

async fn story(map: &str) -> Story {
    let items = [(TOWN, 1), (RANDOM, 1), (LAND, 1), (TALISMAN, 3)];
    let seed = Seed {
        items: &items,
        ..Seed::default()
    };
    let mut story = Story::new("卷轴旅人", seed).await;
    let mut world = story.world.lease().await;
    world.ensure_map_populated(map);
    let start = world
        .data
        .passability
        .random_source_npc_position(map, &mut rand::thread_rng());
    let start = start.expect("a place to stand");
    drop(world);
    story.player.map = map.into();
    (story.player.x, story.player.y) = (start.x, start.y);
    story.player.return_map = "江陵府".into();
    (story.player.return_x, story.player.return_y) = (1_600, 1_600);
    story
}

fn place(story: &Story) -> (String, u16, u16) {
    let player = &story.player;
    (player.map.clone(), player.x, player.y)
}

fn count(story: &Story, item: &str) -> u16 {
    let bag = story.player.inventory.bag.iter().flatten();
    let stacks = bag.filter(|held| held.name == item);
    stacks.map(|held| held.quantity).sum()
}

async fn click(story: &mut Story, item: &str) -> Vec<S2cMsg> {
    let bag = &story.player.inventory.bag;
    let slot = bag
        .iter()
        .position(|held| held.as_ref().is_some_and(|held| held.name == item));
    // The shared second between any two items is not what these tests are on.
    story.player.effects.item_use_cooldown = 0;
    let use_item = C2sMsg::UseItem {
        container: ItemContainer::Bag,
        slot: slot.expect("the item") as u16,
    };
    story.send(use_item).await
}

/// The refusal: the reason for the client and the line in the chat.
fn refused(frames: &[S2cMsg]) -> Option<(String, String)> {
    let reason = frames.iter().find_map(|frame| match frame {
        S2cMsg::ActionResult {
            result: ActionResultKind::Rejected,
            reason,
            ..
        } => Some(reason.clone()),
        _ => None,
    })?;
    let line = frames.iter().find_map(|frame| match frame {
        S2cMsg::Chat { text, .. } => Some(text.clone()),
        _ => None,
    });
    Some((reason, line.unwrap_or_default()))
}

async fn pass(story: &Story, seconds: u64) {
    let clock = story.world.lease().await.simulation_clock.clone();
    clock.advance(Duration::from_secs(seconds)).unwrap();
}

async fn struck(story: &Story) {
    let mut world = story.world.lease().await;
    let now_ms = world.simulation_clock.unix_time_ms();
    world.travel.blow(&story.player.name, "对手", now_ms);
}

#[tokio::test]
async fn both_scrolls_carry_at_once_and_stay() {
    // Arrange
    let mut story = story(FIELD).await;
    let start = place(&story);

    // Act
    let frames = click(&mut story, RANDOM).await;
    let landed = place(&story);
    click(&mut story, TOWN).await;

    // Assert
    assert_eq!(refused(&frames), None);
    assert!(landed.0 == start.0 && landed != start, "{landed:?}");
    assert_eq!(place(&story), ("江陵府".into(), 1_600, 1_600));
    assert_eq!((count(&story, TOWN), count(&story, RANDOM)), (1, 1));
    assert!(story.player.pending_item_use.is_none());
}

#[tokio::test]
async fn a_scroll_works_again_after_ten_seconds() {
    // Arrange
    let mut story = story(FIELD).await;
    click(&mut story, RANDOM).await;
    let landed = place(&story);

    // Act
    pass(&story, 9).await;
    let early = click(&mut story, RANDOM).await;
    let stayed = place(&story);
    pass(&story, 1).await;
    let again = click(&mut story, RANDOM).await;

    // Assert
    let line = "1秒后才能再次使用随机传送卷轴".to_owned();
    assert_eq!(refused(&early), Some(("item-cooldown".into(), line)));
    assert_eq!(stayed, landed);
    assert_eq!(refused(&again), None);
    assert_ne!(place(&story), landed);
}

#[tokio::test]
async fn no_scroll_leaves_a_fight_with_a_player() {
    for item in [TOWN, RANDOM, LAND] {
        // Arrange
        let mut story = story(FIELD).await;
        let start = place(&story);
        struck(&story).await;

        // Act
        let frames = click(&mut story, item).await;

        // Assert
        let line = format!("刚和玩家交过手，10秒后才能使用{item}");
        assert_eq!(
            refused(&frames),
            Some(("pk-charm-restriction".into(), line))
        );
        assert_eq!((place(&story), count(&story, item)), (start, 1));
    }
}

#[tokio::test]
async fn the_open_menu_of_the_land_scroll_does_not_leave_a_fight() {
    // Arrange
    let mut story = story(FIELD).await;
    let start = place(&story);
    let menu = click(&mut story, LAND).await;
    let answer = menu.iter().find_map(|frame| match frame {
        S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            choices,
            ..
        } => Some(C2sMsg::DialogueResponse {
            interaction_id: interaction_id.clone(),
            node_id: node_id.clone(),
            kind: DialogueResponseKind::Choose,
            choice_id: choices[0].id.clone(),
            input_value: String::new(),
        }),
        _ => None,
    });
    struck(&story).await;

    // Act
    let frames = story.send(answer.expect("the menu")).await;

    // Assert
    let lines =
        |frame: &S2cMsg| matches!(frame, S2cMsg::Chat { text, .. } if text.contains("交过手"));
    assert!(frames.iter().any(lines), "{frames:?}");
    assert_eq!(place(&story), start);
    let world = story.world.lease().await;
    assert!(!world.task_dialogues.contains_key(&story.player.name));
}

#[tokio::test]
async fn the_window_of_the_land_scroll_follows_the_same_rules() {
    use xlqy3_shared::v3::codec::V3ActionKind;

    // Arrange
    let mut story = story(FIELD).await;
    let start = place(&story);
    struck(&story).await;
    crate::session::world_job::publish(&story.world, &story.player).await;
    let mut out = crate::session::Out::new();

    // Act
    crate::session::v3::handle_v3_action(
        &mut story.player,
        &story.world,
        &mut out,
        &mut Vec::new(),
        &mut Vec::new(),
        V3ActionKind::LandScrollTravel,
        "江陵府".into(),
        0,
        0,
        0,
        0,
        Default::default(),
    )
    .await
    .unwrap();

    // Assert
    let frames = crate::session::outgoing::game_messages(&out);
    let line =
        |frame: &S2cMsg| matches!(frame, S2cMsg::Chat { text, .. } if text.contains("交过手"));
    assert!(frames.iter().any(line), "{frames:?}");
    assert_eq!(place(&story), start);
}

#[tokio::test]
async fn where_nobody_lands_at_random_the_talisman_is_not_used_up() {
    for item in [RANDOM, TALISMAN] {
        // Arrange
        let mut story = story(TRIAL).await;
        let before = (place(&story), count(&story, item));

        // Act
        let frames = click(&mut story, item).await;

        // Assert
        let line = "你所在的地图不能随机传送".to_owned();
        assert_eq!(
            refused(&frames),
            Some(("item-script-rejected".into(), line))
        );
        assert!(story.player.pending_item_use.is_none());
        assert_eq!((place(&story), count(&story, item)), before);
    }
}

#[tokio::test]
async fn the_scroll_home_works_there_and_a_talisman_elsewhere_is_used_up() {
    // Arrange
    let mut trial = story(TRIAL).await;
    let mut field = story(FIELD).await;

    // Act
    click(&mut trial, TOWN).await;
    click(&mut field, TALISMAN).await;
    field.finish_item_preparation().await;

    // Assert
    assert_eq!(trial.player.map, "江陵府");
    assert_eq!(
        (count(&field, TALISMAN), field.player.map.as_str()),
        (2, FIELD)
    );
}
