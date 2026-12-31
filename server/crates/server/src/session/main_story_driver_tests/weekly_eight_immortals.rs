//! The 八仙 quest once a week (`task_ir/eight_immortals.rs`,
//! `docs/design/baxian-ring.md`).
//!
//! The clock of these worlds stands on the first day of 1970; another week is
//! arranged by dating the last ring a week back.

use super::*;
use crate::quest_ring::{self, is_rolled};
use crate::task_ir::eight_immortals::{QUEST, SPIRITS};
use xlqy3_shared::models::{ItemSlot, TaskCommandKind, TaskLifecycleStatus};

const SECTION: &str = "八仙戒指";
const WEEK: &str = "周";
const FEMALE_RINGS: [&str; 2] = ["缘启之戒", "缘启银戒"];

/// At the end of a round: every spirit found and in the bag.
async fn ready(name: &str, level: u8) -> Story {
    let logs = SPIRITS.map(|(_, log, found)| (log, found));
    let spirits = SPIRITS.map(|(spirit, ..)| (spirit, 1));
    Story::new(
        name,
        Seed {
            vars: &[("八仙元神", 1)],
            logs: &logs,
            active: &[(QUEST, 0)],
            items: &spirits,
            level,
            ..Seed::default()
        },
    )
    .await
}

impl Story {
    async fn envoy(&mut self, choices: &[&str]) -> Vec<String> {
        let mut all = vec!["八仙任务"];
        all.extend(choices);
        self.talk("杭州城", "启缘使者", &all).await
    }

    fn rings(&self) -> Vec<ItemSlot> {
        let bag = self.player.inventory.bag.iter().flatten();
        bag.filter(|item| is_rolled(item)).cloned().collect()
    }

    fn a_week_later(&mut self) {
        let week = crate::task_state::source_value(&self.player, SECTION, WEEK);
        crate::task_state::set_source_value(&mut self.player, SECTION, WEEK, week - 7).unwrap();
    }

    /// The spirits and logs of a whole round, without the errands.
    async fn find_all(&mut self) {
        for (spirit, log, found) in SPIRITS {
            crate::task_state::set_source_log(&mut self.player, log, found).unwrap();
            self.give(spirit, 1).await;
        }
    }
}

#[tokio::test]
async fn the_first_ring_comes_with_everything_and_the_second_alone() {
    // Arrange
    let mut story = ready("八仙两周", 50).await;
    let before = story.purse();

    // Act
    story.envoy(&[]).await;
    let first = story.gained(before);
    story.a_week_later();
    let offer = story.envoy(&["答应帮忙"]).await;
    let begun = (
        story.var("八仙元神"),
        story.log(QUEST),
        story.log("【八仙】断水流"),
    );
    story.find_all().await;
    story.player.level = 58;
    let before = story.purse();
    story.envoy(&[]).await;

    // Assert
    assert_eq!(
        first,
        Purse {
            exp: 233_400,
            gold: 3_000,
            numen: 0,
            fame: 10
        }
    );
    assert!(offer.iter().any(|line| line.starts_with("> ")), "{offer:?}");
    assert_eq!(begun, (1, 0, 0), "a new round forgets the last one");
    assert_eq!(
        story.gained(before),
        Purse {
            exp: 0,
            gold: 0,
            numen: 0,
            fame: 0
        }
    );
    let names: Vec<_> = story.rings().into_iter().map(|ring| ring.name).collect();
    assert_eq!(names, FEMALE_RINGS, "the silver one from level 58 on");
    assert_eq!(quest_ring::times(&story.player), 2);
}

#[tokio::test]
async fn a_man_gets_the_other_ring_of_the_pair() {
    // Arrange
    let mut story = ready("八仙男", 60).await;
    story.player.gender = Gender::Male;

    // Act
    story.envoy(&[]).await;

    // Assert
    let rings = story.rings();
    assert_eq!(rings.len(), 1);
    assert_eq!(rings[0].name, "启缘银戒");
    assert!((2..=5).contains(&rings[0].innate_affixes.len()));
    assert!(!rings[0].bound);
}

#[tokio::test]
async fn one_week_has_one_ring() {
    // Arrange
    let mut story = ready("八仙一周", 60).await;
    story.envoy(&[]).await;

    // Act
    let thanks = story.envoy(&[]).await;
    story.find_all().await;
    crate::task_state::set_source_var(&mut story.player, "八仙元神", 1).unwrap();
    story.kill("无", 0).await;
    let again = story.envoy(&[]).await;

    // Assert
    assert!(said(&thanks, "下") || said(&thanks, "星期一"), "{thanks:?}");
    assert_eq!(story.rings().len(), 1, "{again:?}");
    assert_eq!(story.count("铁拐李元神"), 1, "nothing is taken for nothing");
}

/// Begun on Sunday, handed in on Monday: the ring counts for the new week.
#[tokio::test]
async fn a_round_may_run_into_the_next_week() {
    // Arrange
    let mut story = ready("八仙跨周", 60).await;
    crate::task_state::set_source_value(&mut story.player, SECTION, "次数", 1).unwrap();
    crate::task_state::set_source_value(&mut story.player, SECTION, WEEK, -10).unwrap();

    // Act
    story.envoy(&[]).await;
    let thanks = story.envoy(&[]).await;

    // Assert
    assert_eq!(story.rings().len(), 1);
    assert!(said(&thanks, "星期一"), "{thanks:?}");
}

#[tokio::test]
async fn nobody_replaces_a_spirit_after_the_hand_in() {
    // Arrange
    let givers = [
        ("蓝迦", "武夷山", "为蓝迦报仇", 2, "铁拐李元神"),
        ("断水流", "杭州城", "钟离后人", 6, "汉钟离元神"),
        ("白牡丹", "杭州城", "洞宾指剑", 3, "吕洞宾元神"),
        ("少林叛僧", "杭州城", "少林叛僧", 3, "何仙姑元神"),
        ("金仆一", "杭州城", "采和归元", 3, "蓝采和元神"),
        ("刑部尚书", "杭州城", "刑部尚书", 5, "曹国舅元神"),
    ];
    let mut story = ready("八仙补元神", 60).await;
    for (_, _, variable, value, _) in givers {
        crate::task_state::set_source_var(&mut story.player, variable, value).unwrap();
    }
    for (variable, value) in [("手足情深", 7), ("无师自通", 2)] {
        crate::task_state::set_source_var(&mut story.player, variable, value).unwrap();
    }
    for slot in 0..SPIRITS.len() {
        story.player.inventory.bag[slot] = None;
    }
    story.player.inventory.normalize_source_item_order();
    story.kill("无", 0).await;

    // Act: once before the hand-in, once after it.
    let mut before = Vec::new();
    for (npc, map, _, _, spirit) in givers {
        story.talk(map, npc, &[]).await;
        before.push((spirit, story.count(spirit)));
    }
    for slot in story.player.inventory.bag.iter_mut() {
        *slot = None;
    }
    story.find_all().await;
    story.envoy(&[]).await;
    let mut after = Vec::new();
    for (npc, map, _, _, spirit) in givers {
        story.talk(map, npc, &[]).await;
        after.push((spirit, story.count(spirit)));
    }

    // Assert
    assert_eq!(story.rings().len(), 1);
    assert_eq!(
        before.iter().map(|(_, count)| count).sum::<u32>(),
        6,
        "{before:?}"
    );
    assert_eq!(
        after.iter().map(|(_, count)| count).sum::<u32>(),
        0,
        "{after:?}"
    );
}

/// Somebody kept a second set, in the storehouse and on the cursor.
#[tokio::test]
async fn spirits_of_an_earlier_round_are_worth_nothing() {
    // Arrange
    let mut story = ready("八仙囤货", 60).await;
    story.envoy(&[]).await;
    story.a_week_later();
    for (index, (spirit, ..)) in SPIRITS.iter().enumerate() {
        story.give(spirit, 1).await;
        let from = story
            .player
            .inventory
            .bag
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|item| item.name == *spirit));
        let hoarded = story.player.inventory.bag[from.unwrap()].take();
        match index {
            0 => story.player.inventory.cursor = hoarded,
            _ => story.player.inventory.store[index] = hoarded,
        }
    }
    story.give("四凶徒头颅", 1).await;

    // Act
    story.envoy(&["答应帮忙"]).await;

    // Assert
    assert!(story.player.inventory.cursor.is_none());
    assert!(story.player.inventory.store.iter().all(Option::is_none));
    assert_eq!(story.count("四凶徒头颅"), 0);
    assert_eq!(story.rings().len(), 1, "his ring is his");
}

#[tokio::test]
async fn a_spirit_this_round_did_not_find_does_not_count() {
    // Arrange
    let mut story = ready("八仙借来", 60).await;
    crate::task_state::set_source_log(&mut story.player, "【八仙】古岩精", 0).unwrap();

    // Act
    story.envoy(&[]).await;

    // Assert
    assert!(story.rings().is_empty());
    assert_eq!((story.var("八仙元神"), story.log(QUEST)), (1, 0));
    assert_eq!(story.count("张果老元神"), 1);
}

#[tokio::test]
async fn a_full_bag_loses_nothing_and_the_task_stays_open() {
    // Arrange: two of each spirit, so taking one frees no slot.
    let mut story = ready("八仙满包", 60).await;
    for slot in 0..story.player.inventory.bag.len() {
        match story.player.inventory.bag[slot].as_mut() {
            Some(spirit) => spirit.quantity = 2,
            None => {
                let world = story.world.lease().await;
                story.player.inventory.bag[slot] =
                    Some(world.data.items.new_slot("止血散", 200).unwrap());
            }
        }
    }
    story.player.inventory.normalize_source_item_order();
    let (purse, bag) = (story.purse(), story.player.inventory.bag.clone());

    // Act
    story.envoy(&[]).await;
    let refused = (
        story.purse(),
        story.player.inventory.bag.clone(),
        story.var("八仙元神"),
    );
    let last = story.player.inventory.bag.len() - 1;
    story.player.inventory.bag[last] = None;
    story.player.inventory.normalize_source_item_order();
    story.envoy(&[]).await;

    // Assert
    assert_eq!(refused, (purse, bag, 1));
    assert_eq!(story.rings().len(), 1);
    assert_eq!(story.count("铁拐李元神"), 1);
}

/// One row holds the character, so either all of it is saved or nothing.
#[tokio::test]
async fn the_saved_character_has_the_ring_and_its_week() {
    // Arrange
    let mut story = ready("八仙存档", 60).await;

    // Act
    story.envoy(&[]).await;
    crate::db::save_player(&story.storage_url, &story.account, &story.player).unwrap();
    let loaded = crate::db::load_player(&story.storage_url, &story.account, &story.player.name);

    // Assert
    let loaded = loaded.unwrap().unwrap();
    let rings: Vec<_> = (loaded.inventory.bag.iter().flatten())
        .filter(|item| is_rolled(item))
        .cloned()
        .collect();
    assert_eq!(rings, story.rings());
    assert_eq!(rings.len(), 1);
    assert!(quest_ring::had_this_week(&loaded, 0));
    assert_eq!(
        crate::task_objectives::inventory_count(&loaded, "铁拐李元神"),
        0
    );
}

#[tokio::test]
async fn giving_up_a_repeat_costs_nothing_but_the_way() {
    // Arrange
    let mut story = ready("八仙放弃", 60).await;
    story.envoy(&[]).await;
    story.a_week_later();
    story.envoy(&["答应帮忙"]).await;
    let revision = story.player.task_state.records[QUEST].revision;

    // Act
    story
        .send(C2sMsg::TaskCommand {
            task_id: QUEST.into(),
            kind: TaskCommandKind::Reset,
            expected_revision: revision,
        })
        .await;
    let gone = (
        story.var("八仙元神"),
        story.player.task_state.records[QUEST].status,
    );
    story.envoy(&["答应帮忙"]).await;
    story.find_all().await;
    let before = story.purse();
    story.envoy(&[]).await;

    // Assert
    assert_eq!(gone, (0, TaskLifecycleStatus::Abandoned));
    assert_eq!(story.rings().len(), 2);
    assert_eq!(story.gained(before).exp, 0, "still not the first time");
}

/// 百草堂 asks the log of a teammate, 妙善 the variable of the visitor.
#[tokio::test]
async fn who_finished_once_has_finished_while_at_it_again() {
    // Arrange
    let mut story = ready("八仙伴侣", 60).await;
    story.envoy(&[]).await;
    story.a_week_later();
    story.envoy(&["答应帮忙"]).await;
    let vars = AFTER_THREE_BRANCHES_VARS
        .iter()
        .filter(|(name, _)| *name != "八仙元神");
    for (name, value) in vars.chain(&[("慈航普渡", 1), ("十步一杀", 5)]) {
        crate::task_state::set_source_var(&mut story.player, name, *value).unwrap();
    }
    story.kill("无", 0).await;

    // Act
    let for_teammates = quest_ring::logs_for_a_teammate(&story.player);
    let lines = story.talk("天台山", "妙善", &["居士是世外高人"]).await;

    // Assert
    assert_eq!(story.log(QUEST), 0);
    assert_eq!(for_teammates[QUEST], 1);
    assert!(said(&lines, "武夷山密道"), "{lines:?}");
}

/// Finished before the weeks were counted: no mark, but no second pay either.
#[tokio::test]
async fn an_older_completion_counts_as_the_first_time() {
    // Arrange
    let mut story = Story::new(
        "八仙老号",
        Seed {
            vars: &[("八仙元神", 2)],
            logs: &[(QUEST, 1)],
            items: &[("缘启之戒", 1)],
            level: 60,
            ..Seed::default()
        },
    )
    .await;
    // No mark is an old one, but not on the first day of 1970.
    crate::task_state::set_source_value(&mut story.player, SECTION, WEEK, -10).unwrap();

    // Act
    story.envoy(&["答应帮忙"]).await;
    story.find_all().await;
    let before = story.purse();
    story.envoy(&[]).await;

    // Assert
    assert_eq!(
        story.gained(before),
        Purse {
            exp: 0,
            gold: 0,
            numen: 0,
            fame: 0
        }
    );
    assert_eq!(story.rings().len(), 1);
    assert_eq!(story.count("缘启之戒"), 1, "the old ring is left alone");
}

/// 兑换启缘金戒 and the others rename the piece and raise its class.
#[tokio::test]
async fn the_paid_upgrades_keep_the_lines() {
    // Arrange
    let mut story = ready("八仙升级", 60).await;
    story.envoy(&[]).await;
    let slot = story
        .player
        .inventory
        .bag
        .iter()
        .position(|item| item.as_ref().is_some_and(is_rolled));
    let ring = story.player.inventory.bag[slot.unwrap()].take().unwrap();
    story.player.inventory.craft[0] = Some(ring.clone());
    story.player.inventory.normalize_source_item_order();
    story.player.numen = 2_000_000;
    story.player.gold = 4_000_000;

    // Act
    let lines = story
        .talk("杭州城", "启缘使者", &["提升", "银戒", "提升"])
        .await;

    // Assert
    let after = story.player.inventory.craft[0].clone().unwrap();
    assert_eq!(after.name, "缘启金戒", "{lines:?}");
    assert_eq!(after.innate_affixes, ring.innate_affixes);
    assert!(is_rolled(&after));
}
