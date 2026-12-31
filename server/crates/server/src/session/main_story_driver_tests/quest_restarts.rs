//! 九世乞丐 and 董瓜: a quest that is handed in pays, and does so once.
//!
//! Both send a character after the same robbers. 上当受骗 could not begin,
//! since its script sets a count to 0 that stands at 0 already; 灭门血案 went
//! back to its beginning when it was handed in. Characters who gave up or
//! stopped on the way come back here in the state they were left in.

use super::*;

const ROBBER: &str = "独眼盗贼";
const KEY_ROBBER: &str = "金匙盗贼";
const BEGGAR: &str = "上当受骗";
const MELONS: &str = "灭门血案";

fn beggar_pays() -> Purse {
    Purse {
        exp: 8_500,
        gold: 0,
        numen: 0,
        fame: 1,
    }
}

fn melons_pay() -> Purse {
    Purse {
        exp: 5_800,
        gold: 120,
        numen: 0,
        fame: 1,
    }
}

async fn hunter(name: &str, seed: Seed<'_>) -> Story {
    Story::new(name, Seed { level: 25, ..seed }).await
}

/// 放弃 in the quest list.
async fn give_up(story: &mut Story, quest: &str) {
    let expected_revision = story.player.task_state.records[quest].revision;
    let kind = xlqy3_shared::models::TaskCommandKind::Reset;
    story
        .send(C2sMsg::TaskCommand {
            task_id: quest.into(),
            kind,
            expected_revision,
        })
        .await;
    assert_eq!((story.log(quest), story.var(quest)), (0, 0));
}

/// Hunts for the beggar and hands in twice: what the first and the second pay.
async fn finish_beggar(story: &mut Story) -> (Purse, Purse) {
    story.kill(ROBBER, 20).await;
    let before = story.purse();
    story.talk("杭州城", "九世乞丐", &[]).await;
    let first = story.gained(before);
    let before = story.purse();
    story.talk("杭州城", "九世乞丐", &[]).await;
    (first, story.gained(before))
}

async fn finish_melons(story: &mut Story) -> (Purse, Purse) {
    story.kill(KEY_ROBBER, 20).await;
    story.kill(ROBBER, 3).await;
    let before = story.purse();
    story.talk("杭州城", "董瓜", &[]).await;
    let first = story.gained(before);
    let before = story.purse();
    story.talk("杭州城", "董瓜", &[]).await;
    (first, story.gained(before))
}

#[tokio::test]
async fn the_beggar_pays_once_after_the_hunt() {
    // Arrange
    let mut story = hunter("乞丐奖励", Seed::default()).await;
    story.talk("杭州城", "九世乞丐", &["好吧"]).await;
    let accepted = (story.log(BEGGAR), story.var(BEGGAR));

    // Act
    let (first, second) = finish_beggar(&mut story).await;

    // Assert
    assert_eq!(accepted, (1, 1));
    assert_eq!(
        (first, second),
        (
            beggar_pays(),
            Purse {
                exp: 0,
                gold: 0,
                numen: 0,
                fame: 0
            }
        )
    );
    assert_eq!((story.count("破碗"), story.log(BEGGAR)), (1, 2));
}

#[tokio::test]
async fn the_beggar_pays_nothing_before_the_hunt_is_done() {
    // Arrange
    let mut story = hunter("乞丐未完", Seed::default()).await;
    story.talk("杭州城", "九世乞丐", &["好吧"]).await;
    story.kill(ROBBER, 19).await;
    let before = story.purse();

    // Act
    let lines = story.talk("杭州城", "九世乞丐", &[]).await;

    // Assert
    assert!(said(&lines, "还不够20个呢"), "{lines:?}");
    assert_eq!(story.gained(before).exp, 0);
    assert_eq!((story.count("破碗"), story.log(BEGGAR)), (0, 1));
}

/// 上当受骗 stood in the quest list, but its first step was never booked.
#[tokio::test]
async fn a_beggars_quest_without_a_step_begins_at_the_next_talk() {
    // Arrange
    let seed = Seed {
        active: &[(BEGGAR, 0)],
        ..Seed::default()
    };
    let mut story = hunter("乞丐无步骤", seed).await;
    story.kill(ROBBER, 20).await;

    // Act
    story.talk("杭州城", "九世乞丐", &["好吧"]).await;
    let begun = (story.log(BEGGAR), story.var(BEGGAR));
    let (first, second) = finish_beggar(&mut story).await;

    // Assert
    assert_eq!(begun, (1, 1));
    assert_eq!((first, second.exp), (beggar_pays(), 0));
    assert_eq!(story.count("破碗"), 1);
}

/// 灭门血案 was thrown back to its beginning with a part of the robbers beaten.
#[tokio::test]
async fn a_melon_quest_thrown_back_can_be_finished() {
    // Arrange
    let mut story = hunter("瓜退回", Seed::default()).await;
    story.talk("杭州城", "董瓜", &["岂有此理"]).await;
    crate::task_state::set_source_log(&mut story.player, MELONS, 0).unwrap();
    for objective in story.player.task_state.objectives.values_mut() {
        objective.step = 0;
    }
    story.kill(KEY_ROBBER, 20).await;
    story.kill(ROBBER, 2).await;
    let before = story.purse();
    let lines = story.talk("杭州城", "董瓜", &[]).await;
    let too_early = story.gained(before);

    // Act: the hand-in books the step, and the hunt after it counts.
    story.kill(ROBBER, 1).await;
    story.talk("杭州城", "董瓜", &[]).await;
    let booked = story.log(MELONS);
    let (first, second) = finish_melons(&mut story).await;

    // Assert
    assert!(said(&lines, "大侠千万留神"), "{lines:?}");
    assert_eq!((too_early.exp, booked), (0, 1));
    assert_eq!((first, second.exp), (melons_pay(), 0));
}

#[tokio::test]
async fn both_quests_given_up_unpaid_can_be_taken_again_and_pay_once() {
    // Arrange: both as they were left behind, then given up.
    let seed = Seed {
        active: &[(BEGGAR, 0), (MELONS, 0)],
        vars: &[(MELONS, 1)],
        ..Seed::default()
    };
    let mut story = hunter("两个都放弃", seed).await;
    story.kill(KEY_ROBBER, 20).await;
    give_up(&mut story, BEGGAR).await;
    give_up(&mut story, MELONS).await;

    // Act
    story.talk("杭州城", "董瓜", &["岂有此理"]).await;
    let melons = finish_melons(&mut story).await;
    story.talk("杭州城", "九世乞丐", &["好吧"]).await;
    let beggar = finish_beggar(&mut story).await;

    // Assert
    assert_eq!((melons.0, melons.1.exp), (melons_pay(), 0));
    assert_eq!((beggar.0, beggar.1.exp), (beggar_pays(), 0));
    assert_eq!(
        (story.log(MELONS), story.log(BEGGAR), story.count("破碗")),
        (2, 2, 1)
    );
}

/// Whoever hunts for both at once: the hand-in of one sets the count back that the
/// other one uses too, as in the original, and the other one counts on.
#[tokio::test]
async fn both_quests_at_once_pay_once_each() {
    // Arrange
    let mut story = hunter("两个一起", Seed::default()).await;
    story.talk("杭州城", "董瓜", &["岂有此理"]).await;
    story.talk("杭州城", "九世乞丐", &["好吧"]).await;

    // Act
    let melons = finish_melons(&mut story).await;
    let left = story.var(ROBBER);
    let before = story.purse();
    story.kill(ROBBER, 19).await;
    story.talk("杭州城", "九世乞丐", &[]).await;
    let too_early = story.gained(before).exp;
    story.kill(ROBBER, 1).await;
    story.talk("杭州城", "九世乞丐", &[]).await;

    // Assert
    assert_eq!((melons.0, melons.1.exp), (melons_pay(), 0));
    assert_eq!((left, too_early), (0, 0));
    assert_eq!(story.gained(before), beggar_pays());
    assert!(!story
        .player
        .task_state
        .source_kill_counts
        .contains_key(ROBBER));
}

/// The other way round: 灭门血案 was not finished when the beggar paid.
#[tokio::test]
async fn the_melon_quest_counts_on_after_the_beggar_paid() {
    // Arrange
    let mut story = hunter("先交乞丐", Seed::default()).await;
    story.talk("杭州城", "董瓜", &["岂有此理"]).await;
    story.talk("杭州城", "九世乞丐", &["好吧"]).await;
    let (first, second) = finish_beggar(&mut story).await;

    // Act
    story.kill(KEY_ROBBER, 20).await;
    let before = story.purse();
    story.talk("杭州城", "董瓜", &[]).await;
    let too_early = story.gained(before).exp;
    story.kill(ROBBER, 3).await;
    story.talk("杭州城", "董瓜", &[]).await;

    // Assert
    assert_eq!((first, second.exp, too_early), (beggar_pays(), 0, 0));
    assert_eq!(story.gained(before), melons_pay());
    assert!(story.player.task_state.source_kill_counts.is_empty());
}

#[tokio::test]
async fn a_full_bag_puts_the_bowl_on_the_cursor() {
    // Arrange
    let mut story = hunter("乞丐包满", Seed::default()).await;
    story.talk("杭州城", "九世乞丐", &["好吧"]).await;
    story.kill(ROBBER, 20).await;
    let stone = story
        .world
        .lease()
        .await
        .data
        .items
        .new_slot("蟒蛇鳞", 1)
        .unwrap();
    for slot in story
        .player
        .inventory
        .bag
        .iter_mut()
        .filter(|slot| slot.is_none())
    {
        *slot = Some(stone.clone());
    }
    let before = story.purse();

    // Act
    story.talk("杭州城", "九世乞丐", &[]).await;

    // Assert
    let cursor = story
        .player
        .inventory
        .cursor
        .as_ref()
        .map(|item| item.name.as_str());
    assert_eq!(
        (story.gained(before), story.log(BEGGAR)),
        (beggar_pays(), 2)
    );
    assert_eq!((cursor, story.count("破碗")), (Some("破碗"), 0));
}

/// The next talk asks for `GetItem("破碗","1",$tmp)`, with the count in quotes.
#[tokio::test]
async fn after_the_reward_the_beggar_and_the_antiquary_look_for_the_bowl() {
    // Arrange
    let mut story = hunter("破碗去向", Seed::default()).await;
    story.talk("杭州城", "九世乞丐", &["好吧"]).await;
    story.kill(ROBBER, 20).await;
    story.talk("杭州城", "九世乞丐", &[]).await;

    // Act
    let beggar = story.talk("杭州城", "九世乞丐", &[]).await;
    let antiquary = story.talk("杭州城", "李源", &["我还有其它的事"]).await;

    // Assert
    assert!(said(&beggar, "鉴定一下吧"), "{beggar:?}");
    assert!(said(&antiquary, "患上眼疾"), "{antiquary:?}");
    assert_eq!(story.count("破碗"), 1);
}

const SCALES: &str = "鳞片的奥秘";
const SNAKES: &str = "消灭毒蛇";

/// 消灭毒蛇 thrown back to its beginning after the scales were handed in.
async fn snakes_thrown_back(name: &str) -> Story {
    let seed = Seed {
        level: 46,
        active: &[(SCALES, 1)],
        vars: &[(SCALES, 2)],
        items: &[("蟒蛇鳞", 10)],
        ..Seed::default()
    };
    let mut story = Story::new(name, seed).await;
    story.talk("杭州城", "施老头", &[]).await;
    crate::task_state::activate_from_source(&mut story.player, SNAKES, SNAKES, 0, false).unwrap();
    assert_eq!((story.log(SNAKES), story.count("蟒蛇鳞")), (0, 0));
    story
}

async fn find_scales(story: &mut Story) {
    let world = story.world.lease().await;
    let scales = world.data.items.new_slot("蟒蛇鳞", 10).unwrap();
    drop(world);
    let mut slots = story.player.inventory.bag.iter_mut();
    *slots.find(|slot| slot.is_none()).unwrap() = Some(scales);
}

async fn hunt_snakes(story: &mut Story) {
    for (snake, count) in [("眼镜蛇", 30), ("蝮蛇", 20), ("竹叶青", 10), ("蟒蛇王", 3)] {
        story.kill(snake, count).await;
    }
}

fn snakes_pay() -> Purse {
    Purse {
        exp: 80_000,
        gold: 600,
        numen: 0,
        fame: 1,
    }
}

#[tokio::test]
async fn a_snake_hunt_thrown_back_and_given_up_asks_for_scales_once_more() {
    // Arrange
    let mut story = snakes_thrown_back("毒蛇放弃").await;
    give_up(&mut story, SNAKES).await;
    let before = story.purse();

    // Act
    let empty = story.talk("杭州城", "施老头", &[]).await;
    find_scales(&mut story).await;
    story.talk("杭州城", "施老头", &[]).await;
    let begun = (story.log(SNAKES), story.count("蟒蛇鳞"));
    hunt_snakes(&mut story).await;
    story.talk("杭州城", "施老头", &[]).await;

    // Assert
    assert!(said(&empty, "需要10个蟒蛇鳞呢"), "{empty:?}");
    assert_eq!(begun, (1, 0));
    assert_eq!(story.gained(before), snakes_pay());
}

/// Without giving up: the first hand-in takes ten scales more, and only the
/// hunt after it is paid.
#[tokio::test]
async fn a_snake_hunt_thrown_back_and_kept_takes_scales_after_the_hunt() {
    // Arrange
    let mut story = snakes_thrown_back("毒蛇接着").await;
    let before = story.purse();

    // Act
    hunt_snakes(&mut story).await;
    find_scales(&mut story).await;
    story.talk("杭州城", "施老头", &[]).await;
    let begun = (story.log(SNAKES), story.count("蟒蛇鳞"));
    let early = story.gained(before);
    hunt_snakes(&mut story).await;
    story.talk("杭州城", "施老头", &[]).await;

    // Assert
    assert_eq!((begun, early.exp), ((1, 0), 0));
    assert_eq!(story.gained(before), snakes_pay());
}
