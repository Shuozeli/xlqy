//! 每日任务 v2 and 材料收购 rules (`afk::daily`) with the production
//! declaration.
#![cfg(test)]

use std::collections::HashSet;

use rand::SeedableRng;
use xlqy3_shared::afk::{DailyKind, DailyTask};
use xlqy3_shared::models::{AscClass, ItemSlot, PlayerState, SkillEntry};

use super::daily::{self, Context};
use super::daily_declaration::{
    production_for_tests, DailyCatalogue, DeclaredSpawns, MaterialSkill, SpawnIndex,
};
use crate::items::ItemCatalogue;
use crate::pet_mount::{bag_count, test_items};
use crate::reward_grant::RewardEntry;

const DAY: i32 = 20_400;

fn catalogue() -> &'static DailyCatalogue {
    static CATALOGUE: std::sync::OnceLock<DailyCatalogue> = std::sync::OnceLock::new();
    CATALOGUE.get_or_init(|| production_for_tests(test_items()))
}

fn context(today: i32) -> Context<'static> {
    Context {
        catalogue: catalogue(),
        items: test_items(),
        goals: Some(crate::goals::test_rules()),
        display: Some(crate::afk::activity::test_display()),
        today,
    }
}

/// A character with the three life skills at `rank`.
fn collector(level: u8, rank: u8) -> PlayerState {
    let mut player = PlayerState {
        name: "每日任务测试".into(),
        level,
        ..PlayerState::default()
    };
    player.skills = MaterialSkill::ALL
        .into_iter()
        .map(|skill| SkillEntry {
            skill_id: skill.skill_id().into(),
            level: rank,
            ..SkillEntry::default()
        })
        .collect();
    player
}

fn option(kind: DailyKind, target: &str, map: &str, required: u16) -> DailyTask {
    DailyTask {
        kind,
        target: target.into(),
        map: map.into(),
        required,
        ..DailyTask::default()
    }
}

/// Fixed options of today: kill 野狗×3 (0), 野兔×3 (1); hand in 铁矿石 (2),
/// 葛根 (3), 兔毛 (4), ten each.
fn player() -> PlayerState {
    let mut player = collector(10, 5);
    player.afk.commission_day = DAY;
    player.afk.daily.day = DAY;
    player.afk.daily.tasks = vec![
        option(DailyKind::Kill, "野狗", "仙霞岭", 3),
        option(DailyKind::Kill, "野兔", "杭州城", 3),
        option(DailyKind::Deliver, "铁矿石", "杭州城", 10),
        option(DailyKind::Deliver, "葛根", "杭州城", 10),
        option(DailyKind::Deliver, "兔毛", "杭州城", 10),
    ];
    player
}

fn revision(player: &PlayerState) -> u32 {
    player.afk.daily.revision
}

fn choose(player: &mut PlayerState, index: usize) {
    let revision = revision(player);
    daily::choose(player, DAY, index, revision).expect("choose");
}

fn deliver(player: &mut PlayerState, index: usize) -> Result<String, String> {
    let revision = revision(player);
    daily::deliver(player, &context(DAY), index, revision)
}

fn stack(name: &str, quantity: u16) -> ItemSlot {
    test_items().new_slot(name, quantity).expect("item")
}

/// [`player`] with task 2 (铁矿石×10) picked and `stacks` in the bag.
fn miner(stacks: Vec<ItemSlot>) -> PlayerState {
    let mut player = player();
    for (slot, item) in player.inventory.bag.iter_mut().zip(stacks) {
        *slot = Some(item);
    }
    choose(&mut player, 2);
    player
}

fn fill_bag(player: &mut PlayerState) {
    for slot in player.inventory.bag.iter_mut().filter(|slot| slot.is_none()) {
        *slot = Some(stack("灵芝", 1));
    }
}

// ── 抽题 ─────────────────────────────────────────────────────────────────────

#[test]
fn every_level_draws_two_kills_and_one_material_per_skill_in_reach() {
    for level in 1..=100u8 {
        for rank in [5u8, 6, 7] {
            for seed in 0..10 {
                // Arrange
                let player = collector(level, rank);
                let mut rng = rand::rngs::StdRng::seed_from_u64(seed);

                // Act
                let tasks = daily::draw(&player, catalogue(), &mut rng);

                // Assert
                let what = format!("level {level} rank {rank} seed {seed}: {tasks:?}");
                let kinds: Vec<_> = tasks.iter().map(|task| task.kind).collect();
                use DailyKind::{Deliver, Kill};
                assert_eq!(kinds, [Kill, Kill, Deliver, Deliver, Deliver], "{what}");
                let targets: HashSet<_> = tasks.iter().map(|task| &task.target).collect();
                assert_eq!(targets.len(), 5, "{what}");
                let materials: Vec<_> = tasks[2..]
                    .iter()
                    .map(|task| catalogue().material(&task.target).expect("declared"))
                    .collect();
                let skills: Vec<_> = materials.iter().map(|material| material.skill).collect();
                assert_eq!(skills, MaterialSkill::ALL, "{what}");
                for (material, task) in materials.iter().zip(&tasks[2..]) {
                    assert!(material.rank <= rank, "{what}");
                    let source = material.sources.iter().find(|source| source.map == task.map);
                    assert!(source.expect("declared map").level <= level + 4, "{what}");
                    assert_eq!(task.required, 10);
                }
            }
        }
    }
}

#[test]
fn kill_targets_fit_the_level_and_come_from_two_maps() {
    for level in 2..=100u8 {
        // Arrange
        let player = collector(level, 5);
        let mut rng = rand::rngs::StdRng::seed_from_u64(u64::from(level));

        // Act
        let tasks = daily::draw(&player, catalogue(), &mut rng);

        // Assert
        let levels: Vec<u8> = tasks[..2]
            .iter()
            .map(|task| {
                let kill = catalogue()
                    .kills
                    .iter()
                    .find(|kill| kill.target == task.target && kill.map == task.map);
                kill.expect("declared").level
            })
            .collect();
        for found in levels {
            let near = found + 10 >= level && found <= level + 3;
            assert!(near || (level > 68 && (50..=68).contains(&found)), "{level}: {found}");
        }
        assert_ne!(tasks[0].map, tasks[1].map, "level {level}");
    }
}

#[test]
fn nobody_is_sent_to_a_map_that_was_raised_above_the_character() {
    // Arrange: 3.0 raises the open maps of 华东 to level 60.
    let raised = ["仙霞岭", "天台山", "天目山", "雁荡山", "太湖", "武夷山"];
    let mut catalogue = DailyCatalogue::clone(catalogue());
    catalogue.follow_map_levels(|map| raised.contains(&map).then_some(60));
    for level in 1..50u8 {
        for seed in 0..10 {
            let mut rng = rand::rngs::StdRng::seed_from_u64(seed);

            // Act
            let tasks = daily::draw(&collector(level, 5), &catalogue, &mut rng);

            // Assert
            let kills: Vec<_> = tasks.iter().filter(|task| task.kind == DailyKind::Kill).collect();
            assert_eq!(kills.len(), 2, "level {level}: {tasks:?}");
            for task in kills {
                let fits = catalogue.kills.iter().any(|kill| {
                    kill.target == task.target && kill.map == task.map && kill.level <= level + 3
                });
                assert!(fits, "level {level}: {task:?}");
            }
        }
    }
}

#[test]
fn materials_come_from_the_two_best_ranks_in_reach() {
    // Arrange
    let player = collector(100, 7);

    // Act
    let ranks: HashSet<u8> = (0..60)
        .flat_map(|seed| {
            daily::draw(&player, catalogue(), &mut rand::rngs::StdRng::seed_from_u64(seed))
        })
        .filter_map(|task| catalogue().material(&task.target).map(|material| material.rank))
        .collect();

    // Assert
    assert_eq!(ranks, HashSet::from([6, 7]));
}

#[test]
fn a_missing_life_skill_is_replaced_by_one_more_kill() {
    // Arrange
    let mut player = collector(20, 5);
    player.skills.retain(|skill| skill.skill_id != "生活/采集");

    // Act
    let tasks = daily::draw(&player, catalogue(), &mut rand::rngs::StdRng::seed_from_u64(1));

    // Assert
    let kills = tasks.iter().filter(|task| task.kind == DailyKind::Kill).count();
    assert_eq!((tasks.len(), kills), (5, 3));
}

#[test]
fn the_kill_count_follows_the_ascension_stage() {
    for (asc, count) in [(AscClass::Mortal, 30), (AscClass::Second, 40), (AscClass::Fourth, 50)] {
        // Arrange
        let mut player = collector(60, 5);
        player.asc_class = asc;

        // Act
        let tasks = daily::draw(&player, catalogue(), &mut rand::rngs::StdRng::seed_from_u64(3));

        // Assert
        assert_eq!(tasks[0].required, count);
    }
}

// ── 声明校验 ─────────────────────────────────────────────────────────────────

fn declaration_text() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../data/afk/daily_commissions.json");
    std::fs::read_to_string(path).expect("daily task declaration")
}

/// The declared world, except that `gone` is not yielded anywhere.
struct Without<'a>(DeclaredSpawns<'a>, &'static str);

impl SpawnIndex for Without<'_> {
    fn enemies(&self, map: &str, name: &str, level: u8) -> usize {
        self.0.enemies(map, name, level)
    }
    fn has_level(&self, map: &str, level: u8) -> bool {
        self.0.has_level(map, level)
    }
    fn sources(&self, map: &str, name: &str, skill: MaterialSkill) -> usize {
        self.0.sources(map, name, skill)
    }
    fn enemy_level(&self, map: &str, name: &str) -> Option<u8> {
        self.0.enemy_level(map, name)
    }
    fn yields(&self, skill: MaterialSkill, from: &str, material: &str) -> Option<u8> {
        self.0.yields(skill, from, material).filter(|_| material != self.1)
    }
}

#[test]
fn a_material_no_source_yields_fails_closed() {
    // Arrange
    let spawns = Without(DeclaredSpawns(catalogue()), "孔雀石");

    // Act
    let result = DailyCatalogue::parse(&declaration_text(), &ItemCatalogue::default(), &spawns);

    // Assert
    assert!(format!("{:#}", result.unwrap_err()).contains("孔雀石"));
}

#[test]
fn an_unknown_declaration_version_fails_closed() {
    // Arrange
    let raw = declaration_text().replacen("\"version\": 2", "\"version\": 3", 1);

    // Act
    let result =
        DailyCatalogue::parse(&raw, &ItemCatalogue::default(), &DeclaredSpawns(catalogue()));

    // Assert
    assert!(result.is_err());
}

// ── 选定与退掉 ───────────────────────────────────────────────────────────────

#[test]
fn a_fourth_option_cannot_be_picked() {
    // Arrange
    let mut player = player();
    for index in 0..3 {
        choose(&mut player, index);
    }
    let revision = revision(&player);

    // Act
    let result = daily::choose(&mut player, DAY, 3, revision);

    // Assert
    assert!(result.is_err());
    assert_eq!(player.afk.daily.picked(), 3);
}

#[test]
fn after_three_finished_tasks_the_others_stay_closed() {
    // Arrange
    let mut player = player();
    for index in [0, 1] {
        choose(&mut player, index);
    }
    for _ in 0..3 {
        daily::record_kill(&mut player, &context(DAY), "野狗", "仙霞岭");
        daily::record_kill(&mut player, &context(DAY), "野兔", "杭州城");
    }
    player.inventory.bag[0] = Some(stack("铁矿石", 10));
    choose(&mut player, 2);
    deliver(&mut player, 2).unwrap();
    let revision = revision(&player);

    // Act
    let result = daily::choose(&mut player, DAY, 3, revision);

    // Assert
    assert!(result.is_err());
    assert!(player.afk.daily.tasks[..3].iter().all(|task| task.completed));
    assert_eq!(player.welfare.points, 100, "35 each, capped at 100");
    assert_eq!(player.afk.validate(), Ok(()));
}

#[test]
fn dropping_and_picking_again_resets_the_kill_progress() {
    // Arrange
    let mut player = player();
    choose(&mut player, 0);
    daily::record_kill(&mut player, &context(DAY), "野狗", "仙霞岭");
    let before_drop = player.afk.daily.tasks[0].progress;
    let revision = revision(&player);

    // Act
    daily::drop_task(&mut player, DAY, 0, revision).unwrap();
    daily::record_kill(&mut player, &context(DAY), "野狗", "仙霞岭");
    choose(&mut player, 0);

    // Assert
    assert_eq!(before_drop, 1);
    assert_eq!(player.afk.daily.tasks[0].progress, 0);
}

#[test]
fn a_finished_task_cannot_be_dropped() {
    // Arrange
    let mut player = miner(vec![stack("铁矿石", 10)]);
    deliver(&mut player, 2).unwrap();
    let revision = revision(&player);

    // Act
    let result = daily::drop_task(&mut player, DAY, 2, revision);

    // Assert
    assert!(result.is_err());
    assert!(player.afk.daily.tasks[2].completed);
}

// ── 杀怪 ─────────────────────────────────────────────────────────────────────

#[test]
fn kills_count_only_when_picked_and_on_the_map() {
    // Arrange
    let mut player = player();
    let instance = xlqy3_shared::map_key::instance_key("仙霞岭", "tower", "1");

    // Act
    daily::record_kill(&mut player, &context(DAY), "野狗", "仙霞岭");
    let unpicked = player.afk.daily.tasks[0].progress;
    choose(&mut player, 0);
    for map in ["杭州城", "仙霞岭", instance.as_str()] {
        daily::record_kill(&mut player, &context(DAY), "野狗", map);
    }

    // Assert
    assert_eq!(unpicked, 0);
    assert_eq!(player.afk.daily.tasks[0].progress, 2);
}

#[test]
fn the_last_kill_pays_once_and_leaves_one_reward_to_pick() {
    // Arrange
    let mut player = player();
    choose(&mut player, 0);
    let (numen, gold) = (player.numen, player.gold);

    // Act
    let completed: Vec<_> = (0..5)
        .flat_map(|_| daily::record_kill(&mut player, &context(DAY), "野狗", "仙霞岭"))
        .collect();

    // Assert
    assert_eq!(completed.len(), 1);
    assert_eq!((player.numen, player.gold), (numen + 80, gold + 15_000));
    assert_eq!((player.afk.daily.kill_picks, player.afk.daily.deliver_picks), (1, 0));
    assert_eq!(player.welfare.points, crate::rewards::DAILY_TASK_POINTS);
}

// ── 交付 ─────────────────────────────────────────────────────────────────────

#[test]
fn handing_in_takes_ten_grants_and_credits_thirty_five_points() {
    // Arrange: materials may be in the bag before the task is picked.
    let mut player = miner(vec![stack("铁矿石", 13)]);
    let (numen, gold) = (player.numen, player.gold);

    // Act
    let result = deliver(&mut player, 2);

    // Assert
    let message = result.unwrap();
    assert!(message.starts_with("「每日任务：上交铁矿石」完成："), "{message}");
    assert!(message.contains("钱×15000、元神×80"), "{message}");
    assert_eq!(bag_count(&player, "铁矿石", DAY), 3);
    assert_eq!((player.numen, player.gold), (numen + 80, gold + 15_000));
    assert_eq!(player.welfare.points, 35);
    assert_eq!(player.afk.daily.deliver_picks, 1);
    let sources: Vec<_> =
        player.welfare.pending_grants.iter().map(|grant| grant.source.as_str()).collect();
    assert_eq!(sources, ["daily_task.spend:铁矿石@3", "daily_task:铁矿石@3"]);
}

#[test]
fn too_few_materials_change_nothing() {
    // Arrange
    let mut player = miner(vec![stack("铁矿石", 9)]);
    let before = player.clone();

    // Act
    let result = deliver(&mut player, 2);

    // Assert
    assert!(result.unwrap_err().contains("背包里有9个"));
    assert_eq!(player.afk, before.afk);
    assert_eq!(player.inventory.bag, before.inventory.bag);
    assert!(player.welfare.pending_grants.is_empty());
}

#[test]
fn locked_items_are_not_taken() {
    // Arrange
    let mut player = miner(vec![stack("铁矿石", 10)]);
    player.item_lock = true;

    // Act
    let result = deliver(&mut player, 2);

    // Assert
    assert!(result.unwrap_err().contains("加锁"));
    assert_eq!(bag_count(&player, "铁矿石", DAY), 10);
}

#[test]
fn bound_and_expired_items_are_neither_counted_nor_taken() {
    // Arrange
    let bound = ItemSlot { bound: true, ..stack("铁矿石", 10) };
    let expired = ItemSlot { expires_at_day: DAY - 1, ..stack("铁矿石", 10) };
    let mut short = miner(vec![bound.clone(), expired.clone(), stack("铁矿石", 9)]);
    let mut enough = miner(vec![bound.clone(), expired.clone(), stack("铁矿石", 10)]);

    // Act
    let refused = deliver(&mut short, 2);
    let accepted = deliver(&mut enough, 2);

    // Assert
    assert!(refused.is_err());
    assert!(accepted.is_ok());
    let left: Vec<_> = enough
        .inventory
        .bag
        .iter()
        .take(2)
        .map(|slot| {
            slot.as_ref()
                .map(|item| (item.bound, item.expires_at_day, item.quantity))
        })
        .collect();
    assert_eq!(left, [Some((true, 0, 10)), Some((false, DAY - 1, 10))]);
}

#[test]
fn several_stacks_are_taken_worst_quality_first() {
    // Arrange
    let quality = |quality, quantity| ItemSlot { quality, ..stack("铁矿石", quantity) };
    let mut player = miner(vec![quality(4, 5), quality(0, 4), quality(2, 5)]);

    // Act
    deliver(&mut player, 2).unwrap();

    // Assert
    let left: Vec<_> = player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| item.name == "铁矿石")
        .map(|item| (item.quality, item.quantity))
        .collect();
    assert_eq!(left, [(4, 4)]);
}

#[test]
fn a_double_click_hands_in_once() {
    // Arrange
    let mut player = miner(vec![stack("铁矿石", 20)]);
    let revision = revision(&player);

    // Act
    let first = daily::deliver(&mut player, &context(DAY), 2, revision);
    let second = daily::deliver(&mut player, &context(DAY), 2, revision);

    // Assert
    assert!(first.is_ok() && second.is_err());
    assert_eq!(bag_count(&player, "铁矿石", DAY), 10);
    assert_eq!(player.afk.daily.deliver_picks, 1);
}

#[test]
fn the_fixed_reward_of_a_full_bag_is_kept_for_later_pickup() {
    // Arrange: the hand-in frees no slot and the gem needs one.
    let mut player = miner(vec![stack("铁矿石", 11)]);
    fill_bag(&mut player);

    // Act
    let result = deliver(&mut player, 2);

    // Assert
    assert!(result.is_ok());
    assert!(
        player.inventory.cursor.is_some(),
        "a full bag puts the gem on the cursor instead of losing it"
    );
}

#[test]
fn a_dead_character_cannot_hand_in() {
    // Arrange
    let mut player = miner(vec![stack("铁矿石", 10)]);
    player.dead = true;

    // Act
    let result = deliver(&mut player, 2);

    // Assert
    assert!(result.is_err());
    assert_eq!(bag_count(&player, "铁矿石", DAY), 10);
}

// ── 自选奖励 ─────────────────────────────────────────────────────────────────

#[test]
fn a_finished_task_pays_exactly_one_picked_reward() {
    // Arrange
    let mut player = player();
    player.afk.daily.deliver_picks = 1;
    let first_revision = revision(&player);

    // Act
    let first = daily::pick_reward(
        &mut player, &context(DAY), DailyKind::Deliver, 2, first_revision,
    );
    let resent = daily::pick_reward(
        &mut player, &context(DAY), DailyKind::Deliver, 2, first_revision,
    );
    let revision = revision(&player);
    let again = daily::pick_reward(&mut player, &context(DAY), DailyKind::Deliver, 0, revision);

    // Assert
    assert_eq!(first.unwrap(), "领取自选奖励：精致升级宝石×3、强化宝石×1");
    assert!(resent.is_err() && again.is_err());
    assert_eq!(bag_count(&player, "精致升级宝石", DAY), 3);
    assert_eq!(bag_count(&player, "强化宝石", DAY), 1);
}

#[test]
fn a_full_bag_keeps_the_reward_to_pick() {
    // Arrange
    let mut player = player();
    player.afk.daily.kill_picks = 1;
    fill_bag(&mut player);
    let revision = revision(&player);

    // Act
    let full = daily::pick_reward(&mut player, &context(DAY), DailyKind::Kill, 0, revision);
    player.inventory.bag[0] = None;
    let later = daily::pick_reward(&mut player, &context(DAY), DailyKind::Kill, 0, revision);

    // Assert
    assert!(full.unwrap_err().contains("背包放不下"));
    assert!(later.is_ok());
    assert_eq!(player.afk.daily.kill_picks, 0);
}

// ── 换日 ─────────────────────────────────────────────────────────────────────

#[test]
fn midnight_draws_new_options_and_keeps_unpicked_rewards() {
    // Arrange
    let mut player = miner(vec![stack("铁矿石", 10)]);
    player.afk.daily.kill_picks = 2;
    let revision = revision(&player);
    let mut rng = rand::rngs::StdRng::seed_from_u64(4);

    // Act
    let same_day = super::commissions::roll(&mut player, catalogue(), DAY, &mut rng);
    let next_day = super::commissions::roll(&mut player, catalogue(), DAY + 1, &mut rng);
    let stale = daily::deliver(&mut player, &context(DAY + 1), 2, revision);

    // Assert
    assert!(!same_day && next_day);
    assert_eq!(player.afk.daily.day, DAY + 1);
    assert_eq!(player.afk.daily.picked(), 0);
    assert_eq!(player.afk.daily.kill_picks, 2);
    assert!(stale.is_err(), "a command made before midnight is refused");
}

#[test]
fn yesterdays_tasks_do_not_count_before_the_new_draw() {
    // Arrange: past midnight, the minute roll has not run yet.
    let mut player = miner(vec![stack("铁矿石", 10)]);
    choose(&mut player, 0);
    let revision = revision(&player);

    // Act
    daily::record_kill(&mut player, &context(DAY + 1), "野狗", "仙霞岭");
    let result = daily::deliver(&mut player, &context(DAY + 1), 2, revision);

    // Assert
    assert_eq!(player.afk.daily.tasks[0].progress, 0);
    assert!(result.is_err());
}

// ── 材料收购 ─────────────────────────────────────────────────────────────────

#[test]
fn six_materials_are_bought_every_day_two_per_skill_one_of_them_low() {
    for today in DAY..DAY + 40 {
        // Arrange / Act
        let rows = daily::purchases(catalogue(), today);
        let tomorrow = daily::purchases(catalogue(), today + 1);

        // Assert
        let shape: Vec<_> = rows.iter().map(|row| (row.skill, row.rank <= 3)).collect();
        let expected: Vec<_> =
            MaterialSkill::ALL.into_iter().flat_map(|skill| [(skill, true), (skill, false)]).collect();
        assert_eq!(shape, expected);
        assert!(rows.iter().zip(&tomorrow).all(|(a, b)| a.name != b.name), "rotates daily");
    }
}

/// A character carrying `portions` portions of purchase row `index`.
fn seller(index: usize, portions: u16) -> (PlayerState, String) {
    let name = daily::purchases(catalogue(), DAY)[index].name.clone();
    let mut player = player();
    for slot in 0..portions {
        player.inventory.bag[usize::from(slot)] = Some(stack(&name, 10));
    }
    (player, name)
}

fn sell(player: &mut PlayerState, day: i32, index: usize, pet: bool) -> Result<String, String> {
    let revision = revision(player);
    daily::sell(player, &context(day), index, pet, revision)
}

#[test]
fn a_character_sells_five_portions_a_day() {
    // Arrange
    let (mut player, name) = seller(0, 6);
    let gold = player.gold;

    // Act
    let results: Vec<bool> = (0..6).map(|_| sell(&mut player, DAY, 0, false).is_ok()).collect();

    // Assert
    assert_eq!(results, [true, true, true, true, true, false]);
    assert_eq!(bag_count(&player, &name, DAY), 10);
    assert!(player.gold > gold);
    assert_eq!(daily::view(&player, catalogue(), DAY).purchases_left, 0);
    assert_eq!(daily::view(&player, catalogue(), DAY + 1).purchases_left, 5);
}

#[test]
fn selling_needs_no_finished_daily_task_and_a_resend_sells_once() {
    // Arrange
    let (mut player, name) = seller(1, 2);
    let revision = revision(&player);

    // Act
    let first = daily::sell(&mut player, &context(DAY), 1, false, revision);
    let resent = daily::sell(&mut player, &context(DAY), 1, false, revision);

    // Assert
    assert!(first.is_ok() && resent.is_err());
    assert_eq!(bag_count(&player, &name, DAY), 10);
    assert_eq!(player.afk.daily.purchases, 1);
}

#[test]
fn only_peeled_materials_trade_for_pet_materials() {
    // Arrange: rows 4 and 5 are the peeled ones.
    let (mut ore_seller, _) = seller(0, 1);
    let (mut hide_seller, _) = seller(4, 1);
    let gold = hide_seller.gold;

    // Act
    let ore = sell(&mut ore_seller, DAY, 0, true);
    let hide = sell(&mut hide_seller, DAY, 4, true);

    // Assert
    assert!(ore.is_err());
    assert!(hide.unwrap().ends_with("灵泉露×1"));
    assert_eq!(bag_count(&hide_seller, "灵泉露", DAY), 1);
    assert_eq!(hide_seller.gold, gold, "instead of the normal reward");
}

#[test]
fn locked_bound_and_too_few_materials_are_not_bought() {
    // Arrange
    let (mut locked, name) = seller(0, 1);
    locked.item_lock = true;
    let (mut bound, _) = seller(0, 1);
    bound.inventory.bag[0].as_mut().unwrap().bound = true;
    let (mut short, _) = seller(0, 1);
    short.inventory.bag[0].as_mut().unwrap().quantity = 9;

    // Act
    let results = [&mut locked, &mut bound, &mut short].map(|player| {
        (sell(player, DAY, 0, false).is_err(), bag_count(player, &name, DAY), player.afk.daily.purchases)
    });

    // Assert
    assert_eq!(results, [(true, 10, 0), (true, 10, 0), (true, 9, 0)]);
}

#[test]
fn every_band_pays_its_declared_gold() {
    for (rank, gold) in [(0, 5_000), (2, 5_000), (3, 15_000), (5, 30_000), (7, 50_000)] {
        // Arrange
        let band = catalogue().band(rank).expect("band");

        // Act
        let reward = super::commissions::describe_rewards(&band.rewards);

        // Assert
        assert!(reward.starts_with(&format!("钱×{gold}")), "rank {rank}: {reward}");
    }
}

#[test]
fn the_purchase_pays_more_gold_than_an_npc_for_every_material() {
    // Arrange: an NPC pays half the base price of a plain item.
    let catalogue = catalogue();
    let count = u64::from(catalogue.purchase.count);

    // Act
    let worse: Vec<_> = catalogue
        .materials
        .iter()
        .filter_map(|material| {
            let base = test_items().definition(&material.name).expect("material").economy.base_price;
            let npc = u64::try_from(base).expect("price") * count / 2;
            let band = catalogue
                .purchase
                .bands
                .iter()
                .find(|band| (band.min_rank..=band.max_rank).contains(&material.rank))
                .expect("band");
            let paid = band.rewards.iter().find_map(|reward| match reward {
                RewardEntry::Gold { amount } => Some(*amount),
                _ => None,
            })?;
            (paid <= npc).then(|| format!("{} {npc} >= {paid}", material.name))
        })
        .collect();

    // Assert
    assert!(worse.is_empty(), "{worse:?}");
}
