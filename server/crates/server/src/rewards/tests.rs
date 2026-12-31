//! 奖励核心 rules: 活跃度 accrual and caps, chest claims and the account
//! limit, 签到 milestones, the weekly 元宝 cap, 满级经验转元神 and the ledger.

use std::path::Path;
use std::sync::OnceLock;

use rand::{rngs::StdRng, SeedableRng};
use xlqy3_shared::models::{AscClass, PlayerState};
use xlqy3_shared::welfare::{WelfareResult, WelfareState};

use super::ledger::RewardLedgerEntry;
use super::*;
use crate::items::ItemCatalogue;

/// The production goal rules (`GameData::goals` of a test world).
fn goal_rules() -> Option<&'static crate::goals::GoalRules> {
    Some(crate::goals::test_rules())
}

/// 2026-11-19 (a Thursday).
const TODAY: i32 = 20_776;

fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| ItemCatalogue::load(&data_dir()).expect("items"))
}

fn character(name: &str) -> PlayerState {
    let mut player = PlayerState {
        name: name.into(),
        level: 60,
        ..PlayerState::default()
    };
    player.task_state.source_day = TODAY;
    player
}

fn with_points(name: &str, points: u16) -> PlayerState {
    let mut player = character(name);
    player.welfare.day = TODAY;
    player.welfare.week = week_of(TODAY);
    player.welfare.points = points;
    player
}

fn rng() -> StdRng {
    StdRng::seed_from_u64(7)
}

fn is_inlay_gem(name: &str) -> bool {
    crate::equipment_progression::inlay::all_gem_names().any(|gem| gem == name)
}

fn gem_count(player: &PlayerState) -> u32 {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| is_inlay_gem(&item.name))
        .map(|item| u32::from(item.quantity))
        .sum()
}

fn bag_count(player: &PlayerState, name: &str) -> u32 {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| item.name == name)
        .map(|item| u32::from(item.quantity))
        .sum()
}

#[test]
fn today_constant_is_the_nineteenth_of_november_2026() {
    // Arrange
    let date = chrono::NaiveDate::from_ymd_opt(2026, 11, 19).unwrap();

    // Act
    let day = crate::inventory::day_number(date);

    // Assert
    assert_eq!(day, TODAY);
}

#[test]
fn reward_items_exist_in_the_catalogue() {
    // Arrange
    let placeholders = [tables::RANDOM_INLAY_GEM, tables::TODAY_WUXING_KEY];
    let mut names: Vec<&str> = Vec::new();
    for chest in &CHESTS {
        names.extend(chest.reward.items.iter().map(|(name, _)| *name));
        names.extend(chest.bonus.map(|(name, _)| name));
    }
    for milestone in &SIGN_MILESTONES {
        names.extend(milestone.reward.items.iter().map(|(name, _)| *name));
    }
    names.extend(SIGN_DAILY.items.iter().map(|(name, _)| *name));
    names.retain(|name| !placeholders.contains(name));
    names.extend(tables::WUXING_KEYS);
    names.extend(crate::equipment_progression::inlay::all_gem_names());

    // Act
    let missing: Vec<&str> = names
        .into_iter()
        .filter(|name| items().definition(name).is_none())
        .collect();

    // Assert
    assert!(missing.is_empty(), "unknown reward items: {missing:?}");
}

#[test]
fn each_cycle_completion_gives_five_points_up_to_ten() {
    // Arrange
    let mut player = character("循环");
    crate::task_state::set_source_value(&mut player, "Day", "循环活动", 3).unwrap();
    reconcile_cycle(&mut player, goal_rules(), TODAY);
    crate::task_state::set_source_value(&mut player, "Day", "循环活动", 11).unwrap();

    // Act
    reconcile_cycle(&mut player, goal_rules(), TODAY);

    // Assert: 特殊奖励 sets the counter to 11; only ten completions count.
    assert_eq!(player.welfare.cycle_counted, 10);
    assert_eq!(player.welfare.points, 50);
}

#[test]
fn yesterdays_cycle_counter_gives_no_points_before_the_daily_reset() {
    // Arrange: ten completions yesterday; the minute tick has not yet
    // cleared the source Day section.
    let mut player = character("隔夜");
    crate::task_state::set_source_value(&mut player, "Day", "循环活动", 10).unwrap();
    player.task_state.source_day = TODAY - 1;

    // Act
    reconcile_cycle(&mut player, goal_rules(), TODAY);

    // Assert
    assert_eq!(player.welfare.points, 0);
    assert_eq!(player.welfare.cycle_counted, 0);
}

#[test]
fn online_hours_give_five_points_each_for_at_most_two_hours() {
    // Arrange
    let mut player = character("在线");

    // Act
    for _ in 0..(3 * 60) {
        tick_online_minute(&mut player, goal_rules(), TODAY);
    }

    // Assert
    assert_eq!(player.welfare.online_points, ONLINE_MAX_POINTS);
    assert_eq!(player.welfare.points, 10);
}

#[test]
fn event_kill_counts_once_a_day() {
    // Arrange
    let mut player = character("活动");
    credit_kill(&mut player, goal_rules(), "小金猪", TODAY, true);

    // Act
    let again = credit_kill(&mut player, goal_rules(), "灵鼠", TODAY, true);

    // Assert
    assert!(!again);
    assert_eq!(player.welfare.points, EVENT_POINTS);
}

#[test]
fn manual_boss_kill_counts_as_event_and_boss() {
    // Arrange
    let mut player = character("首领");

    // Act
    credit_kill(&mut player, goal_rules(), "九幽魔君", TODAY, true);

    // Assert
    assert_eq!(player.welfare.event_points, EVENT_POINTS);
    assert_eq!(player.welfare.boss_points, BOSS_POINTS);
    assert_eq!(player.welfare.points, 20);
}

#[test]
fn boss_killed_by_the_assistant_gives_only_event_points() {
    // Arrange
    let mut player = character("挂机");

    // Act
    credit_kill(&mut player, goal_rules(), "邪灵瘟王", TODAY, false);

    // Assert
    assert_eq!(player.welfare.boss_points, 0);
    assert_eq!(player.welfare.points, EVENT_POINTS);
}

#[test]
fn ordinary_monsters_give_no_points() {
    // Arrange
    let mut player = character("野外");

    // Act
    let credited = credit_kill(&mut player, goal_rules(), "野猪", TODAY, true);

    // Assert
    assert!(!credited);
    assert_eq!(player.welfare.points, 0);
}

#[test]
fn kill_classes_cover_the_event_tables() {
    // Arrange
    let names = [
        "远古神兽",
        "五行妖王",
        "骷髅战将",
        "涅火刀将",
        "红衣鬼魅",
        "野猪",
    ];

    // Act
    let classes = names.map(crate::world::welfare_kill_class);

    // Assert
    assert_eq!(
        classes,
        [
            Some(KillClass::Boss),
            Some(KillClass::Boss),
            Some(KillClass::Event),
            Some(KillClass::Event),
            Some(KillClass::Event),
            None,
        ]
    );
}

#[test]
fn points_never_exceed_the_daily_cap() {
    // Arrange
    let mut player = with_points("封顶", 95);
    player.welfare.cycle_counted = 0;
    crate::task_state::set_source_value(&mut player, "Day", "循环活动", 2).unwrap();

    // Act
    reconcile_cycle(&mut player, goal_rules(), TODAY);

    // Assert
    assert_eq!(player.welfare.points, POINTS_CAP);
}

#[test]
fn a_new_day_clears_daily_counters_but_keeps_sign_in_and_week() {
    // Arrange
    let mut player = with_points("跨天", 80);
    player.welfare.chests_claimed = 0b11;
    player.welfare.sign_month = 202_611;
    player.welfare.sign_mask = 0b111;
    player.welfare.week_item_gold = 40;
    player.welfare.cap_exp_remainder = 5;

    // Act
    roll(&mut player.welfare, TODAY + 1);

    // Assert
    assert_eq!(player.welfare.points, 0);
    assert_eq!(player.welfare.chests_claimed, 0);
    assert_eq!(player.welfare.sign_mask, 0b111);
    assert_eq!(player.welfare.week_item_gold, 40);
    assert_eq!(player.welfare.cap_exp_remainder, 5);
}

#[test]
fn monday_starts_a_new_item_gold_week() {
    // Arrange: 2026-11-23 is the next Monday.
    let mut player = with_points("周一", 0);
    player.welfare.week_item_gold = 300;

    // Act
    roll(&mut player.welfare, TODAY + 4);

    // Assert
    assert_eq!(player.welfare.week, TODAY + 4);
    assert_eq!(player.welfare.week_item_gold, 0);
}

#[test]
fn chest_needs_enough_points() {
    // Arrange
    let mut player = with_points("不足", 39);
    let mut claims = AccountChestClaims::default();

    // Act
    let result = claim_chest(
        &mut player,
        items(),
        &mut claims,
        Some("acct"),
        1,
        TODAY,
        &mut rng(),
    );

    // Assert
    assert_eq!(result, Err(WelfareResult::NotEnoughPoints));
    assert_eq!(player.welfare.chests_claimed, 0);
}

#[test]
fn chest_grants_its_items_once_and_queues_a_ledger_grant() {
    // Arrange
    let mut player = with_points("宝箱", 40);
    let mut claims = AccountChestClaims::default();
    claim_chest(
        &mut player,
        items(),
        &mut claims,
        Some("acct"),
        1,
        TODAY,
        &mut rng(),
    )
    .expect("first claim");

    // Act
    let again = claim_chest(
        &mut player,
        items(),
        &mut claims,
        Some("acct"),
        1,
        TODAY,
        &mut rng(),
    );

    // Assert
    assert_eq!(again, Err(WelfareResult::AlreadyClaimed));
    assert_eq!(bag_count(&player, "强化宝石"), 2);
    assert!(player.inventory.bag.iter().flatten().all(|item| item.bound));
    assert_eq!(player.welfare.pending_grants.len(), 1);
    assert_eq!(player.welfare.pending_grants[0].source, "activity_chest:40");
    let granted = &player.welfare.pending_grants[0].items;
    assert_eq!(granted.len(), 2);
    assert_eq!(granted[0], ("强化宝石".to_owned(), 2));
    assert_eq!(granted[1].1, 1);
    assert!(is_inlay_gem(&granted[1].0), "{granted:?}");
}

#[test]
fn third_character_of_an_account_cannot_claim_the_same_day() {
    // Arrange
    let mut claims = AccountChestClaims::default();
    for name in ["一号", "二号"] {
        let mut player = with_points(name, 20);
        claim_chest(
            &mut player,
            items(),
            &mut claims,
            Some("acct"),
            0,
            TODAY,
            &mut rng(),
        )
        .expect("claim within the limit");
    }
    let mut third = with_points("三号", 20);

    // Act
    let result = claim_chest(
        &mut third,
        items(),
        &mut claims,
        Some("acct"),
        0,
        TODAY,
        &mut rng(),
    );

    // Assert
    assert_eq!(result, Err(WelfareResult::AccountLimit));
    assert_eq!(third.gold, PlayerState::default().gold);
}

#[test]
fn a_character_holding_a_slot_keeps_claiming_its_other_chests() {
    // Arrange
    let mut claims = AccountChestClaims::default();
    claims.seed(TODAY, [("acct".to_owned(), "二号".to_owned())]);
    let mut first = with_points("一号", 40);
    claim_chest(
        &mut first,
        items(),
        &mut claims,
        Some("acct"),
        0,
        TODAY,
        &mut rng(),
    )
    .unwrap();

    // Act
    let second_chest = claim_chest(
        &mut first,
        items(),
        &mut claims,
        Some("acct"),
        1,
        TODAY,
        &mut rng(),
    );

    // Assert
    assert!(second_chest.is_ok());
    assert_eq!(claims.count("acct", TODAY), 2);
    assert_eq!(claims.count("acct", TODAY + 1), 0);
}

#[test]
fn full_bag_refuses_a_chest_without_any_change() {
    // Arrange
    let mut player = with_points("满包", 40);
    let filler = items().new_source_slot("金创药", 1).unwrap();
    for slot in &mut player.inventory.bag {
        *slot = Some(filler.clone());
    }
    let before = player.clone();
    let mut claims = AccountChestClaims::default();

    // Act
    let result = claim_chest(
        &mut player,
        items(),
        &mut claims,
        Some("acct"),
        1,
        TODAY,
        &mut rng(),
    );

    // Assert
    assert_eq!(result, Err(WelfareResult::BagFull));
    assert_eq!(player.inventory.bag, before.inventory.bag);
    assert_eq!(player.welfare, before.welfare);
    assert_eq!(claims.count("acct", TODAY), 0);
}

#[test]
fn eighty_point_chest_item_gold_respects_the_weekly_cap() {
    // Arrange
    let mut player = with_points("元宝", 80);
    player.welfare.week_item_gold = WEEK_ITEM_GOLD_CAP - 5;
    let mut claims = AccountChestClaims::default();

    // Act
    claim_chest(
        &mut player,
        items(),
        &mut claims,
        Some("acct"),
        3,
        TODAY,
        &mut rng(),
    )
    .unwrap();

    // Assert: XLQY 3.0 replaces retired 元宝 with 仙币 (no item_gold minted).
    assert_eq!(player.item_gold, 0);
    assert_eq!(player.gold, PlayerState::default().gold + 100_000);
    assert_eq!(player.welfare.pending_grants[0].item_gold, 0);
}

#[test]
fn a_capped_chest_tells_the_player_how_much_was_withheld() {
    // Arrange: in XLQY 3.0 the 80 chest grants 钱×100000 instead of retired 元宝.
    let mut player = with_points("通知", 80);
    player.welfare.week_item_gold = WEEK_ITEM_GOLD_CAP - 5;
    let mut claims = AccountChestClaims::default();

    // Act
    let claimed = claim_chest(
        &mut player,
        items(),
        &mut claims,
        Some("acct"),
        3,
        TODAY,
        &mut rng(),
    )
    .unwrap();

    // Assert
    assert!(
        claimed.message.contains("钱×100000") && !claimed.message.contains("元宝"),
        "{}",
        claimed.message
    );
}

#[test]
fn monthly_sign_milestones_are_exempt_from_the_weekly_cap() {
    // Arrange: the weekly cap is already used up; 3.0 grants 仙币 instead of 元宝.
    let mut player = with_points("累签", 0);
    player.welfare.sign_month = 202_611;
    player.welfare.sign_mask = 0b11_1111;
    player.welfare.week_item_gold = WEEK_ITEM_GOLD_CAP;

    // Act
    let claimed = sign_in(&mut player, items(), TODAY, &mut rng()).expect("sign-in");

    // Assert
    assert_eq!(player.item_gold, 0);
    assert!(player.gold >= 300_000);
    assert_eq!(player.welfare.week_item_gold, WEEK_ITEM_GOLD_CAP);
    assert!(!claimed.message.contains("未发放"), "{}", claimed.message);
    assert_eq!(player.welfare.pending_grants[1].item_gold, 0);
}

#[test]
fn sign_in_is_once_a_day() {
    // Arrange
    let mut player = character("签到");
    sign_in(&mut player, items(), TODAY, &mut rng()).expect("first sign-in");

    // Act
    let again = sign_in(&mut player, items(), TODAY, &mut rng());

    // Assert
    assert_eq!(again, Err(WelfareResult::AlreadySigned));
    assert_eq!(
        player.gold,
        PlayerState::default().gold + u64::from(SIGN_DAILY.gold)
    );
    assert_eq!(player.welfare.sign_mask, 1 << 18);
}

#[test]
fn seventh_signed_day_adds_the_milestone_reward() {
    // Arrange: six earlier days of November signed, none of them today.
    let mut player = character("七天");
    player.welfare.sign_month = 202_611;
    player.welfare.sign_mask = 0b11_1111;

    // Act
    let claimed = sign_in(&mut player, items(), TODAY, &mut rng()).expect("sign-in");

    // Assert
    assert!(claimed.message.contains("累计7天"));
    assert_eq!(player.welfare.sign_milestones, 0b1);
    assert_eq!(player.item_gold, 0);
    assert_eq!(bag_count(&player, "强化宝石"), 1 + 3);
    assert_eq!(bag_count(&player, "洗练石"), 0);
    assert_eq!(bag_count(&player, "神器碎片"), 0);
    assert_eq!(bag_count(&player, "遗落宝箱钥匙"), 1);
    assert_eq!(gem_count(&player), 1 + 2);
    let sources: Vec<_> = player
        .welfare
        .pending_grants
        .iter()
        .map(|grant| grant.source.as_str())
        .collect();
    assert_eq!(sources, ["sign_in", "sign_in_milestone:7"]);
}

#[test]
fn a_new_month_starts_an_empty_calendar() {
    // Arrange
    let mut player = character("新月");
    player.welfare.sign_month = 202_610;
    player.welfare.sign_mask = u32::MAX >> 1;
    player.welfare.sign_milestones = 0b1111;

    // Act
    sign_in(&mut player, items(), TODAY, &mut rng()).unwrap();

    // Assert
    assert_eq!(player.welfare.sign_month, 202_611);
    assert_eq!(player.welfare.sign_mask, 1 << 18);
    assert_eq!(player.welfare.sign_milestones, 0);
}

#[test]
fn experience_at_the_cap_converts_to_numen() {
    // Arrange
    let mut player = PlayerState {
        level: 60,
        asc_class: AscClass::Mortal,
        numen: 7,
        ..PlayerState::default()
    };

    // Act
    let (leveled, level) = xlqy3_shared::formulas::add_exp(&mut player, 250_000);

    // Assert
    assert_eq!((leveled, level, player.exp), (false, 60, 0));
    assert_eq!(player.numen, 9);
    assert_eq!(player.welfare.cap_exp_remainder, 50_000);
}

#[test]
fn experience_below_the_cap_still_levels_and_never_converts() {
    // Arrange
    let mut player = PlayerState {
        level: 10,
        asc_class: AscClass::Mortal,
        ..PlayerState::default()
    };

    // Act
    xlqy3_shared::formulas::add_exp(&mut player, 20_000);

    // Assert
    assert!(player.level > 10);
    assert_eq!(player.numen, 0);
    assert_eq!(player.welfare, WelfareState::default());
}

#[test]
fn exp_pill_at_the_cap_is_refused_before_any_conversion() {
    // Arrange
    let player = PlayerState {
        level: 60,
        asc_class: AscClass::Mortal,
        ..PlayerState::default()
    };
    let intent = crate::inventory::ItemScriptUse {
        container: xlqy3_shared::models::ItemContainer::Bag,
        slot: 0,
        selected_item: items().new_slot("经验丹", 1).unwrap(),
        script_file: r"\task\物品\经验丹.txt".into(),
        delay_ticks: 0,
    };

    // Act
    let refused = crate::task_ir::exp_pill::refused_at_cap(&player, &intent);

    // Assert: the session rejects the use before the script's AddExp runs,
    // so the pill neither levels nor converts.
    assert!(refused);
    assert_eq!(player.welfare.cap_exp_remainder, 0);
}

#[test]
fn minted_numen_is_queued_as_one_ledger_grant() {
    // Arrange
    let mut player = PlayerState {
        level: 60,
        ..PlayerState::default()
    };
    xlqy3_shared::formulas::add_exp(&mut player, 300_000);

    // Act
    queue_exp_conversion_grant(&mut player, TODAY);

    // Assert
    assert_eq!(player.welfare.cap_numen_unledgered, 0);
    assert_eq!(player.welfare.pending_grants.len(), 1);
    assert_eq!(player.welfare.pending_grants[0].source, SOURCE_EXP_TO_NUMEN);
    assert_eq!(player.welfare.pending_grants[0].numen, 3);
}

#[test]
fn status_reports_claimable_chests_and_the_account_slot() {
    // Arrange
    let player = with_points("状态", 45);

    // Act
    let status = status(
        &player,
        &StatusContext {
            today: TODAY,
            account_claimers: 2,
            account_slot_held: false,
        },
    );

    // Assert: the account limit is reached, so nothing is claimable.
    assert_eq!(status.points, 45);
    assert!(status.chests.iter().all(|chest| !chest.claimable));
    assert_eq!(status.sign_today, 19);
    assert_eq!(status.sign_month_days, 30);
    assert!(status.at_level_cap);
}

#[test]
fn ledger_rejects_item_names_that_break_the_encoding() {
    // Arrange
    let entry = RewardLedgerEntry {
        id: 0,
        at_unix_ms: 0,
        account: "acct".into(),
        character: "角色".into(),
        source: "sign_in".into(),
        day: TODAY,
        gold: 0,
        numen: 0,
        item_gold: 0,
        items: vec![("坏|名字".into(), 1)],
    };

    // Act
    let result = entry.validate();

    // Assert
    assert!(result.is_err());
}

#[test]
fn world_records_committed_grants_in_the_ledger_tail() {
    // Arrange
    let mut world = crate::world::World::new(
        std::collections::HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let grant = RewardGrant {
        source: SOURCE_SIGN_IN.into(),
        day: TODAY,
        gold: 10_000,
        numen: 10,
        ..RewardGrant::default()
    };

    // Act
    world.record_reward_grants("acct", "角色", vec![grant]);

    // Assert
    let row = world.reward_ledger_recent.back().expect("ledger row");
    assert_eq!(
        (
            row.account.as_str(),
            row.character.as_str(),
            row.source.as_str(),
            row.gold
        ),
        ("acct", "角色", "sign_in", 10_000)
    );
}

#[test]
fn ambassador_menu_lists_its_entries_and_leave() {
    // Arrange
    let player = with_points("大使", 20);
    let status = status(
        &player,
        &StatusContext {
            today: TODAY,
            account_claimers: 0,
            account_slot_held: false,
        },
    );
    let facts = ambassador::MenuFacts {
        daily: None,
        goals: None,
        status: &status,
        player: &player,
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 19).unwrap(),
        now: chrono::NaiveTime::from_hms_opt(19, 0, 0).unwrap(),
        tower: Some(tower_facts(3, 6)),
        pet_mount: None,
    };

    // Act
    let (_, message) = ambassador::open("ambassador-1".into(), "npc-1".into(), &facts);

    // Assert
    let xlqy3_shared::models::S2cMsg::DialogueNode { choices, kind, .. } = message else {
        panic!("not a dialogue node");
    };
    assert_eq!(kind, xlqy3_shared::models::DialogueNodeKind::ChoiceTable);
    let labels: Vec<_> = choices.iter().map(|choice| choice.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "今日日常",
            "每日任务",
            "本周周常",
            "活跃度与福利",
            "赛季与成就",
            "进入通天塔",
            "兑换礼包码",
            "活动日历",
            "离开"
        ]
    );
}

#[test]
fn ambassador_daily_line_fits_the_dialogue_limit() {
    // Arrange
    let player = with_points("日常", 0);
    let status = status(
        &player,
        &StatusContext {
            today: TODAY,
            account_claimers: 0,
            account_slot_held: false,
        },
    );
    let facts = ambassador::MenuFacts {
        daily: None,
        goals: None,
        status: &status,
        player: &player,
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 22).unwrap(),
        now: chrono::NaiveTime::from_hms_opt(7, 0, 0).unwrap(),
        tower: Some(tower_facts(3, 6)),
        pet_mount: None,
    };
    let (mut dialogue, _) = ambassador::open("ambassador-1".into(), "npc-1".into(), &facts);

    // Act: a Sunday morning lists every window, the longest text.
    let messages = [
        ambassador::show(&mut dialogue, &ambassador::Target::Daily, &facts),
        ambassador::show(&mut dialogue, &ambassador::Target::Calendar, &facts),
        ambassador::show(&mut dialogue, &ambassador::Target::Weekly, &facts),
        ambassador::show(&mut dialogue, &ambassador::Target::Tower, &facts),
    ];

    // Assert
    for message in messages {
        let xlqy3_shared::models::S2cMsg::DialogueNode {
            text,
            presentation,
            kind,
            ..
        } = message
        else {
            panic!("not a dialogue node");
        };
        assert!(encoding_rs::GBK.encode(&text).0.len() < 499, "{text}");
        // Line nodes are paged; menu tables (本周周常, 通天塔) are not.
        assert_eq!(
            presentation.pages.is_empty(),
            kind == xlqy3_shared::models::DialogueNodeKind::ChoiceTable
        );
    }
}

fn tower_facts(week_best: u8, sweep_limit: u8) -> ambassador::TowerFacts {
    ambassador::TowerFacts {
        week_best,
        all_time_best: 8,
        next_floor: week_best + 1,
        top_floor: 30,
        sweep_limit,
        sweep_left_today: 10,
    }
}

fn node_parts(message: xlqy3_shared::models::S2cMsg) -> (String, String, Vec<String>) {
    let xlqy3_shared::models::S2cMsg::DialogueNode {
        node_id,
        text,
        choices,
        ..
    } = message
    else {
        panic!("not a dialogue node");
    };
    (
        node_id,
        text,
        choices.into_iter().map(|choice| choice.id).collect(),
    )
}

#[test]
fn weekly_page_shows_this_weeks_tower_floor_and_offers_the_sweep() {
    // Arrange
    let player = with_points("周常", 0);
    let status = status(
        &player,
        &StatusContext {
            today: TODAY,
            account_claimers: 0,
            account_slot_held: false,
        },
    );
    let facts = ambassador::MenuFacts {
        daily: None,
        goals: None,
        status: &status,
        player: &player,
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 19).unwrap(),
        now: chrono::NaiveTime::from_hms_opt(19, 0, 0).unwrap(),
        tower: Some(tower_facts(3, 6)),
        pet_mount: None,
    };
    let (mut dialogue, _) = ambassador::open("ambassador-1".into(), "npc-1".into(), &facts);

    // Act
    let message = ambassador::show(&mut dialogue, &ambassador::Target::Weekly, &facts);

    // Assert
    let (node_id, text, choices) = node_parts(message);
    assert_eq!(node_id, ambassador::NODE_WEEKLY);
    assert!(text.contains("通天塔本周最高第3层"), "{text}");
    assert!(text.contains("可扫荡至第6层"), "{text}");
    assert!(!text.contains("即将开放"), "{text}");
    assert_eq!(choices, ["enter", "sweep", "back"]);
}

#[test]
fn tower_page_without_sweep_room_offers_only_entering() {
    // Arrange
    let player = with_points("登塔", 0);
    let status = status(
        &player,
        &StatusContext {
            today: TODAY,
            account_claimers: 0,
            account_slot_held: false,
        },
    );
    let facts = ambassador::MenuFacts {
        daily: None,
        goals: None,
        status: &status,
        player: &player,
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 19).unwrap(),
        now: chrono::NaiveTime::from_hms_opt(19, 0, 0).unwrap(),
        tower: Some(tower_facts(6, 6)),
        pet_mount: None,
    };
    let (mut dialogue, _) = ambassador::open("ambassador-1".into(), "npc-1".into(), &facts);

    // Act
    let message = ambassador::show(&mut dialogue, &ambassador::Target::Tower, &facts);

    // Assert
    let (node_id, text, choices) = node_parts(message);
    assert_eq!(node_id, ambassador::NODE_TOWER);
    assert!(text.contains("下次从第7层开始"), "{text}");
    assert_eq!(choices, ["enter", "back"]);
    assert_eq!(
        ambassador::interpret(
            &dialogue,
            ambassador::NODE_TOWER,
            xlqy3_shared::models::DialogueResponseKind::Choose,
            "enter"
        ),
        Some(ambassador::Intent::EnterTower)
    );
}

#[test]
fn weekly_schedule_no_longer_lists_the_tower_as_coming_soon() {
    // Arrange
    let weekly = schedule::WEEKLY;

    // Act
    let tower = weekly.iter().find(|(name, _)| *name == "通天塔");

    // Assert
    let (_, when) = tower.expect("通天塔 row");
    assert!(!when.contains("即将开放"));
    assert!(ambassador::tower_entry_available());
}

#[test]
fn a_cleared_tower_floor_gives_ten_points_once_a_day() {
    // Arrange
    let mut player = with_points("爬塔", 95);

    // Act
    let first = credit_tower_clear(&mut player, goal_rules(), TODAY);
    let second = credit_tower_clear(&mut player, goal_rules(), TODAY);

    // Assert
    assert!(first);
    assert!(!second);
    assert_eq!(
        player.welfare.points, POINTS_CAP,
        "the daily cap still holds"
    );
    assert_eq!(player.welfare.tower_points, TOWER_POINTS);
    let shown = status(
        &player,
        &StatusContext {
            today: TODAY,
            account_claimers: 0,
            account_slot_held: false,
        },
    );
    let source = shown
        .sources
        .iter()
        .find(|source| source.label == "通天塔")
        .expect("tower source");
    assert_eq!((source.points, source.max_points), (10, 10));
}

#[test]
fn sixty_and_hundred_point_chests_and_every_milestone_give_refine_stones() {
    // Arrange
    let stones = |reward: &Reward| {
        reward
            .items
            .iter()
            .filter(|(name, _)| *name == "洗练石")
            .map(|(_, quantity)| *quantity)
            .sum::<u16>()
    };

    // Act
    let chests: Vec<u16> = CHESTS.iter().map(|chest| stones(&chest.reward)).collect();
    let milestones: Vec<u16> = SIGN_MILESTONES
        .iter()
        .map(|milestone| stones(&milestone.reward))
        .collect();

    // Assert: XLQY 3.0 removes retired 洗练石 and 神器碎片 from all chests and sign milestones.
    assert_eq!(chests, [0, 0, 0, 0, 0]);
    assert_eq!(milestones, [0, 0, 0, 0]);
    let shards = |reward: &Reward| {
        reward
            .items
            .iter()
            .filter(|(name, _)| *name == "神器碎片" || *name == "70级神器碎片")
            .map(|(_, quantity)| *quantity)
            .sum::<u16>()
    };
    assert!(CHESTS.iter().all(|c| shards(&c.reward) == 0));
    assert!(SIGN_MILESTONES.iter().all(|m| shards(&m.reward) == 0));
}

fn pet_mount_facts() -> ambassador::PetMountFacts {
    use xlqy3_shared::pet_mount::Trial;
    let difficulties = vec![
        ("普通".to_owned(), 0),
        ("困难".to_owned(), 3),
        ("噩梦".to_owned(), 6),
    ];
    ambassador::PetMountFacts {
        trials: vec![
            ambassador::TrialFacts {
                trial: Trial::BeastValley,
                runs_used: 1,
                runs_max: 2,
                progress: Some(4),
                difficulties: Vec::new(),
                floors: vec![11, 8, 1],
                best_floor: 12,
            },
            ambassador::TrialFacts {
                trial: Trial::WindTerrace,
                runs_used: 0,
                runs_max: 2,
                progress: None,
                difficulties,
                floors: Vec::new(),
                best_floor: 0,
            },
        ],
        pet: "宠物雪刃虎：灵泉有效期至 2026-11-26，资质4级（属性+12%）".into(),
        mount: "坐骑灵风：3阶".into(),
        spring_rule:
            "灵泉有效期内，出战宠物每5秒回复500点生命，不消耗任何东西，不能复活。每次兑换加7天，最多保留14天。"
                .into(),
        exchanges: vec![
            ambassador::ExchangeFacts {
                id: "dew".into(),
                cost: "灵泉露×1".into(),
                days: 7,
            },
            ambassador::ExchangeFacts {
                id: "numen".into(),
                cost: "元神×20000".into(),
                days: 7,
            },
        ],
        aptitude_next: Ok((5, "兽魂石".into(), 5)),
        tier_next: Err("坐骑已达到最高10阶".into()),
    }
}

fn pet_mount_menu_facts<'a>(
    player: &'a PlayerState,
    status: &'a xlqy3_shared::welfare::WelfareStatus,
) -> ambassador::MenuFacts<'a> {
    ambassador::MenuFacts {
        status,
        player,
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 19).unwrap(),
        now: chrono::NaiveTime::from_hms_opt(19, 0, 0).unwrap(),
        tower: Some(tower_facts(3, 6)),
        pet_mount: Some(pet_mount_facts()),
        daily: None,
        goals: None,
    }
}

fn plain_status(player: &PlayerState) -> xlqy3_shared::welfare::WelfareStatus {
    status(
        player,
        &StatusContext {
            today: TODAY,
            account_claimers: 0,
            account_slot_held: false,
        },
    )
}

#[test]
fn ambassador_menu_adds_the_trials_and_the_spirit_envoy() {
    // Arrange
    let player = with_points("灵兽", 0);
    let status = plain_status(&player);
    let facts = pet_mount_menu_facts(&player, &status);

    // Act
    let (_, message) = ambassador::open("ambassador-1".into(), "npc-1".into(), &facts);

    // Assert
    let (_, _, choices) = node_parts(message);
    assert_eq!(
        choices,
        [
            "daily", "afk", "weekly", "welfare", "goals", "tower", "trials", "spirit", "gift_code", "calendar",
            "leave"
        ]
    );
}

#[test]
fn trials_page_lists_every_difficulty_and_maps_choices_to_entries() {
    // Arrange
    let player = with_points("灵兽", 0);
    let status = plain_status(&player);
    let facts = pet_mount_menu_facts(&player, &status);
    let (mut dialogue, _) = ambassador::open("ambassador-1".into(), "npc-1".into(), &facts);

    // Act
    let message = ambassador::show(&mut dialogue, &ambassador::Target::Trials, &facts);

    // Assert
    let (node_id, text, choices) = node_parts(message);
    assert_eq!(node_id, ambassador::NODE_TRIALS);
    assert!(
        text.contains("灵兽谷") && text.contains("今日奖励1/2次"),
        "{text}"
    );
    assert!(encoding_rs::GBK.encode(&text).0.len() < 499, "{text}");
    assert_eq!(choices.len(), 7);
    assert_eq!(
        ambassador::interpret(
            &dialogue,
            ambassador::NODE_TRIALS,
            xlqy3_shared::models::DialogueResponseKind::Choose,
            "trial:wind_terrace:2"
        ),
        Some(ambassador::Intent::EnterTrial(
            xlqy3_shared::pet_mount::Trial::WindTerrace,
            2
        ))
    );
}

#[test]
fn spirit_page_offers_exchanges_and_only_available_raises() {
    // Arrange
    let player = with_points("灵兽", 0);
    let status = plain_status(&player);
    let facts = pet_mount_menu_facts(&player, &status);
    let (mut dialogue, _) = ambassador::open("ambassador-1".into(), "npc-1".into(), &facts);

    // Act
    let message = ambassador::show(&mut dialogue, &ambassador::Target::Spirit, &facts);

    // Assert
    let (node_id, text, choices) = node_parts(message);
    assert_eq!(node_id, ambassador::NODE_SPIRIT);
    assert!(
        text.contains("灵泉有效期至 2026-11-26") && text.contains("坐骑已达到最高10阶"),
        "{text}"
    );
    assert!(encoding_rs::GBK.encode(&text).0.len() < 499, "{text}");
    assert_eq!(choices, ["spring:dew", "spring:numen", "aptitude", "back"]);
    assert_eq!(
        ambassador::interpret(
            &dialogue,
            ambassador::NODE_SPIRIT,
            xlqy3_shared::models::DialogueResponseKind::Choose,
            "spring:numen"
        ),
        Some(ambassador::Intent::SpringExchange("numen".into()))
    );
    assert_eq!(
        ambassador::interpret(
            &dialogue,
            ambassador::NODE_SPIRIT,
            xlqy3_shared::models::DialogueResponseKind::Choose,
            "mount_tier"
        ),
        None,
        "a raise that is not offered is rejected"
    );
}

#[test]
fn daily_page_lists_the_remaining_trial_runs() {
    // Arrange
    let player = with_points("灵兽", 0);
    let status = plain_status(&player);
    let facts = pet_mount_menu_facts(&player, &status);
    let (mut dialogue, _) = ambassador::open("ambassador-1".into(), "npc-1".into(), &facts);

    // Act
    let message = ambassador::show(&mut dialogue, &ambassador::Target::Daily, &facts);

    // Assert
    let (_, text, _) = node_parts(message);
    assert!(
        text.contains("灵兽谷还可领奖1次，御风台还可领奖2次"),
        "{text}"
    );
}

#[test]
fn a_trial_clear_credits_ten_points_once_a_day() {
    // Arrange
    let mut player = with_points("灵兽", 0);

    // Act
    let first = credit_trial_clear(&mut player, goal_rules(), TODAY);
    let second = credit_trial_clear(&mut player, goal_rules(), TODAY);

    // Assert
    assert!(first && !second);
    assert_eq!(player.welfare.trial_points, TRIAL_POINTS);
    assert_eq!(player.welfare.points, 10);
}

#[test]
fn ambassador_daily_and_calendar_pages_no_longer_list_the_removed_quiz() {
    // Arrange: 07:00 on a weekday, so every window of the day is upcoming.
    let player = with_points("日历", 0);
    let status = plain_status(&player);
    let facts = ambassador::MenuFacts {
        daily: None,
        goals: None,
        status: &status,
        player: &player,
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 19).unwrap(),
        now: chrono::NaiveTime::from_hms_opt(7, 0, 0).unwrap(),
        tower: None,
        pet_mount: None,
    };
    let (mut dialogue, _) = ambassador::open("ambassador-1".into(), "npc-1".into(), &facts);

    // Act
    let daily = ambassador::show(&mut dialogue, &ambassador::Target::Daily, &facts);
    let calendar = ambassador::show(&mut dialogue, &ambassador::Target::Calendar, &facts);

    // Assert
    let (_, daily_text, _) = node_parts(daily);
    let (_, calendar_text, _) = node_parts(calendar);
    assert!(daily_text.contains("稍后开始"), "{daily_text}");
    assert!(calendar_text.contains("试炼幻境"), "{calendar_text}");
    for text in [&daily_text, &calendar_text] {
        assert!(!text.contains("知识竞赛"), "{text}");
        assert!(!text.contains("12:30"), "{text}");
        assert!(!text.contains("19:30"), "{text}");
    }
    assert!(schedule::EVENTS.iter().all(|event| event.name != "知识竞赛"));
}

#[test]
fn todays_wuxing_key_rotates_by_day_number() {
    // Arrange: five consecutive days from 2026-11-19 (day 20776, 20776 mod 5 = 1).
    let days = TODAY..TODAY + 6;

    // Act
    let keys: Vec<&str> = days.map(tables::wuxing_key_for).collect();

    // Assert
    assert_eq!(
        keys,
        ["木宝箱钥匙", "水宝箱钥匙", "火宝箱钥匙", "土宝箱钥匙", "金宝箱钥匙", "木宝箱钥匙"]
    );
}

#[test]
fn chest_description_names_todays_key() {
    // Arrange
    let player = with_points("说明", 0);

    // Act
    let status = status(
        &player,
        &StatusContext {
            today: TODAY + 1,
            account_claimers: 0,
            account_slot_held: false,
        },
    );

    // Assert
    let contents: Vec<&str> = status
        .chests
        .iter()
        .map(|chest| chest.contents.as_str())
        .collect();
    assert_eq!(
        contents,
        [
            "水宝箱钥匙×1、钱×30000、元神×30",
            "强化宝石×2、随机属性宝石×1",
            "强化幸运符×1、兽魂石×2、水宝箱钥匙×1、元神×50",
            "强化宝石×3、随机属性宝石×1、遗落宝箱钥匙×1、钱×100000",
            "天兽令×1、强化保护×1、随机属性宝石×2、遗落宝箱钥匙×1、钱×150000，1/3概率额外强化宝石×1",
        ]
    );
    assert_eq!(
        status.sign_daily_contents,
        "强化宝石×1、随机属性宝石×1、钱×50000、元神×50"
    );
}

#[test]
fn twenty_point_chest_grants_todays_key_and_records_its_real_name() {
    // Arrange
    let mut player = with_points("钥匙", 20);
    let mut claims = AccountChestClaims::default();

    // Act
    let claimed = claim_chest(
        &mut player,
        items(),
        &mut claims,
        Some("acct"),
        0,
        TODAY,
        &mut rng(),
    )
    .expect("claim");

    // Assert
    assert_eq!(bag_count(&player, "木宝箱钥匙"), 1);
    assert_eq!(
        player.welfare.pending_grants[0].items,
        vec![("木宝箱钥匙".to_owned(), 1)]
    );
    assert!(claimed.message.contains("木宝箱钥匙×1"), "{}", claimed.message);
}

#[test]
fn resolved_rewards_contain_only_catalogue_items() {
    // Arrange
    let mut all = vec![SIGN_DAILY.clone()];
    all.extend(CHESTS.iter().map(|chest| chest.reward.clone()));
    all.extend(SIGN_MILESTONES.iter().map(|milestone| milestone.reward.clone()));

    // Act
    let resolved: Vec<Reward> = all
        .iter()
        .map(|reward| reward.resolved(TODAY, &mut rng()))
        .collect();

    // Assert
    for (reward, before) in resolved.iter().zip(&all) {
        let units = |reward: &Reward| reward.items.iter().map(|(_, n)| u32::from(*n)).sum::<u32>();
        assert_eq!(units(reward), units(before));
        for (name, _) in reward.items.iter() {
            assert!(items().definition(name).is_some(), "unresolved {name}");
        }
    }
}

#[test]
fn daily_sign_in_grants_a_rolled_attribute_gem() {
    // Arrange
    let mut player = character("宝石");

    // Act
    sign_in(&mut player, items(), TODAY, &mut rng()).expect("sign-in");

    // Assert
    assert_eq!(gem_count(&player), 1);
    assert_eq!(bag_count(&player, "强化宝石"), 1);
    assert_eq!(player.numen, PlayerState::default().numen + 50);
    let granted = &player.welfare.pending_grants[0].items;
    assert!(granted.iter().all(|(name, _)| items().definition(name).is_some()));
}

#[test]
fn full_bag_refuses_a_milestone_sign_in_without_any_change() {
    // Arrange: the 28th day adds 13 more items to the daily ones.
    let mut player = character("满包签到");
    player.welfare.sign_month = 202_611;
    player.welfare.sign_mask = (1 << 27) - 1;
    player.welfare.sign_milestones = 0b0111;
    let filler = items().new_source_slot("金创药", 1).unwrap();
    for slot in &mut player.inventory.bag {
        *slot = Some(filler.clone());
    }
    player.inventory.bag[0] = None;
    let before = player.clone();

    // Act
    let result = sign_in(
        &mut player,
        items(),
        TODAY + 9,
        &mut rng(),
    );

    // Assert
    assert_eq!(result, Err(WelfareResult::BagFull));
    assert_eq!(player.inventory.bag, before.inventory.bag);
    assert_eq!(player.welfare.sign_mask, before.welfare.sign_mask);
    assert!(player.welfare.pending_grants.is_empty());
}

#[test]
fn a_welfare_gold_reward_stops_at_max_gold_and_records_only_the_credit() {
    // Arrange
    let mut player = character("满仓");
    player.gold = crate::shop::SOURCE_MAX_GOLD - 40;
    let reward = Reward {
        gold: 1_000,
        numen: 0,
        item_gold: 0,
        items: std::borrow::Cow::Borrowed(&[]),
    };

    // Act
    let applied = apply_reward(
        &mut player,
        items(),
        &reward,
        "test".into(),
        TODAY,
        WeeklyCap::Capped,
    )
    .expect("reward applies");

    // Assert
    assert_eq!(player.gold, crate::shop::SOURCE_MAX_GOLD);
    assert_eq!(applied.grant.gold, 40);
}

#[test]
fn a_gift_code_is_typed_into_an_input_and_a_wrong_one_again() {
    // Arrange
    use xlqy3_shared::models::{DialogueNodeKind, DialogueResponseKind, S2cMsg};
    let player = with_points("兑换", 0);
    let context = StatusContext {
        today: TODAY,
        account_claimers: 0,
        account_slot_held: false,
    };
    let status = status(&player, &context);
    let facts = ambassador::MenuFacts {
        daily: None,
        goals: None,
        status: &status,
        player: &player,
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 19).unwrap(),
        now: chrono::NaiveTime::from_hms_opt(19, 0, 0).unwrap(),
        tower: None,
        pet_mount: None,
    };
    let (mut dialogue, _) = ambassador::open("i-1".into(), "npc".into(), &facts);
    let answer = |dialogue: &ambassador::AmbassadorDialogue, node: &str, kind, choice: &str| {
        ambassador::interpret(dialogue, node, kind, choice)
    };

    // Act
    let chosen = answer(
        &dialogue,
        ambassador::NODE_MAIN,
        DialogueResponseKind::Choose,
        ambassador::CHOICE_GIFT_CODE,
    );
    let input = ambassador::show(&mut dialogue, &ambassador::Target::GiftCode, &facts);
    let typed = answer(
        &dialogue,
        ambassador::NODE_GIFT_CODE,
        DialogueResponseKind::SubmitInput,
        "",
    );
    let refused = ambassador::gift_code_result(&mut dialogue, Err("不对".into()), &player);
    let S2cMsg::DialogueNode { node_id: node, .. } = refused else {
        panic!("not a dialogue node");
    };
    let again = answer(&dialogue, &node, DialogueResponseKind::Continue, "");

    // Assert
    let to_input = Some(ambassador::Intent::Show(ambassador::Target::GiftCode));
    assert_eq!(chosen, to_input);
    assert!(matches!(
        input,
        S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Input,
            input_max_bytes: 40,
            ..
        }
    ));
    assert_eq!(typed, Some(ambassador::Intent::RedeemCode));
    assert_eq!(again, to_input);
}
