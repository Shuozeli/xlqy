//! 活动任务: picked 每日任务 rows, the goals that start by themselves,
//! progress, completion, abandon, reset and the task log projection
//! (`afk::activity`).
#![cfg(test)]

use xlqy3_shared::afk::{DailyKind, DailyTask};
use xlqy3_shared::encode::{decode_s2c, encode_s2c};
use xlqy3_shared::i18n::{outbound::localize_frame, Locale};
use xlqy3_shared::models::{PlayerState, S2cMsg, TaskLifecycleStatus, TaskObjectiveKind};

use super::activity;
use super::commissions;
use super::daily::Context;
use super::daily_declaration::{production_for_tests, DailyCatalogue};
use super::declaration::ActivityEvent;
use crate::items::ItemCatalogue;

/// A server-local day number (2025-11-14).
const DAY: i32 = 20_406;

const ALL_GOALS: [&str; 9] = [
    "daily/tower",
    "daily/beast_valley",
    "daily/wind_terrace",
    "weekly/active",
    "daily/east_materials",
    "daily/central_elites",
    "daily/dungeon_runs",
    "weekly/east_harvest",
    "weekly/world_bosses",
];

fn catalogue() -> &'static DailyCatalogue {
    static CATALOGUE: std::sync::OnceLock<DailyCatalogue> = std::sync::OnceLock::new();
    CATALOGUE.get_or_init(|| production_for_tests(granting_items()))
}

fn context() -> Context<'static> {
    Context {
        catalogue: catalogue(),
        items: granting_items(),
        goals: Some(crate::goals::test_rules()),
        display: Some(crate::afk::activity::test_display()),
        today: DAY,
    }
}

fn display() -> Option<&'static activity::Display> {
    Some(activity::test_display())
}

/// Today's options: 野狗×2 to kill, 铁矿石×10 to hand in.
fn player() -> PlayerState {
    let mut player = PlayerState {
        name: "活动任务测试".into(),
        level: 30,
        ..PlayerState::default()
    };
    player.afk.commission_day = DAY;
    player.afk.daily.day = DAY;
    player.afk.daily.tasks = vec![
        DailyTask {
            target: "野狗".into(),
            map: "仙霞岭".into(),
            required: 2,
            ..DailyTask::default()
        },
        DailyTask {
            kind: DailyKind::Deliver,
            target: "铁矿石".into(),
            map: "杭州城".into(),
            required: 10,
            ..DailyTask::default()
        },
    ];
    player.welfare.day = DAY;
    player.welfare.week = crate::rewards::week_of(DAY);
    player
}

/// [`player`] with the goals of the day and week running.
fn player_with_goals() -> PlayerState {
    let mut player = player();
    activity::refresh(&mut player, display(), &ItemCatalogue::default(), DAY);
    player
}

fn choose(player: &mut PlayerState, number: usize) -> String {
    activity::accept(player, &context(), &format!("activity:commission/{number}")).expect("choose")
}

/// The production item catalogue: rewards now include a rolled 随机属性宝石,
/// which the grant only accepts for catalogue items.
fn granting_items() -> &'static ItemCatalogue {
    crate::pet_mount::test_items()
}

fn goal<'a>(player: &'a PlayerState, id: &str) -> &'a xlqy3_shared::afk::ActivityTask {
    player.afk.activities.iter().find(|task| task.id == id).expect("goal")
}

fn task_records(player: &PlayerState) -> Vec<xlqy3_shared::models::TaskLifecycleRecord> {
    match crate::task_state::snapshot(player, &crate::world::test_game_data()) {
        S2cMsg::TaskSnapshot { records, .. } => records,
        _ => unreachable!(),
    }
}

fn task_objectives(player: &PlayerState) -> Vec<xlqy3_shared::models::TaskObjectiveRecord> {
    match crate::task_state::snapshot(player, &crate::world::test_game_data()) {
        S2cMsg::TaskSnapshot { objectives, .. } => objectives,
        _ => unreachable!(),
    }
}

#[test]
fn production_activity_declaration_parses_with_daily_and_weekly_goals() {
    // Arrange
    let items = ItemCatalogue::default();

    // Act
    let catalogue = super::declaration::activities_for_tests(&items);

    // Assert
    let ids: Vec<_> = catalogue.tasks.iter().map(|task| task.id.as_str()).collect();
    assert_eq!(
        ids,
        ALL_GOALS
    );
}

#[test]
fn unknown_activity_declaration_version_fails_closed() {
    // Arrange
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../data/afk/activity_tasks.json");
    let raw = std::fs::read_to_string(path)
        .unwrap()
        .replacen("\"version\": 1", "\"version\": 2", 1);

    // Act
    let result = super::declaration::ActivityCatalogue::parse(&raw, &ItemCatalogue::default());

    // Assert
    assert!(result.is_err());
}

#[test]
fn choosing_a_daily_task_puts_it_in_the_task_log() {
    // Arrange
    let mut player = player();
    let seq_before = player.task_state.transition_seq;

    // Act
    let text = choose(&mut player, 1);

    // Assert
    assert_eq!(text, "已选定「每日任务：击败野狗」。");
    assert!(player.task_state.transition_seq > seq_before);
    let records = task_records(&player);
    let [record] = records.as_slice() else {
        panic!("one row, got {records:?}");
    };
    assert_eq!(record.id, "activity:commission/1");
    assert!(record.activity);
    assert_eq!(record.status, TaskLifecycleStatus::Active);
    assert_eq!(record.task_type, "活动任务");
    assert_eq!(record.npc_names, ["活动大使"]);
    assert_eq!(record.activity_map, "仙霞岭");
    assert_eq!(record.requirement_text, "到仙霞岭击败野狗，共2只");
    assert_eq!(record.reward_text, "元神×80、钱×15000、随机属性宝石×1");
    let objective = &task_objectives(&player)[0];
    assert_eq!(objective.kind, TaskObjectiveKind::Kill);
    assert_eq!((objective.target.as_str(), objective.progress, objective.required), ("野狗", 0, 2));
}

#[test]
fn a_material_task_is_an_item_objective_in_the_task_log() {
    // Arrange
    let mut player = player();

    // Act
    choose(&mut player, 2);

    // Assert
    let record = &task_records(&player)[0];
    assert_eq!(record.title, "每日任务：上交铁矿石");
    assert_eq!(record.requirement_text, "在每日日常里交铁矿石，共10个（杭州城等地可以得到）");
    let objective = &task_objectives(&player)[0];
    assert_eq!(objective.kind, TaskObjectiveKind::Item);
    assert_eq!((objective.target.as_str(), objective.progress, objective.required), ("铁矿石", 0, 10));
}

#[test]
fn kills_advance_and_complete_the_task_log_row() {
    // Arrange
    let mut player = player();
    choose(&mut player, 1);
    let revision_before = player.afk.daily.tasks[0].revision;

    // Act
    commissions::record_kill(&mut player, &context(), "野狗", 0, "仙霞岭");
    let halfway = (task_records(&player)[0].clone(), task_objectives(&player)[0].clone());
    commissions::record_kill(&mut player, &context(), "野狗", 0, "仙霞岭");

    // Assert
    assert_eq!((halfway.1.progress, halfway.1.required), (1, 2));
    assert!(halfway.0.revision > revision_before);
    assert_eq!(halfway.0.revision, halfway.1.revision);
    assert_eq!(task_records(&player)[0].status, TaskLifecycleStatus::Completed);
}

#[test]
fn the_day_and_week_goals_start_without_accepting() {
    // Arrange
    let mut player = player();
    let seq_before = player.task_state.transition_seq;

    // Act
    let (changed, messages) =
        activity::refresh(&mut player, display(), &ItemCatalogue::default(), DAY);

    // Assert
    assert!(changed && messages.is_empty());
    assert!(player.task_state.transition_seq > seq_before);
    let ids: Vec<_> = player.afk.activities.iter().map(|task| task.id.as_str()).collect();
    assert_eq!(ids, ALL_GOALS);
}

#[test]
fn a_tower_goal_counts_real_clears_and_grants_its_reward_once() {
    // Arrange: no refresh since midnight, the goal starts with the clear.
    let mut player = player();
    let gold_before = player.gold;
    let clear = |player: &mut PlayerState| {
        activity::record(player, display(), granting_items(), ActivityEvent::TowerFloorClear, DAY)
    };

    // Act
    let first = clear(&mut player);
    let second = clear(&mut player);

    // Assert
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].starts_with("活动任务「每日通天塔」完成"), "{first:?}");
    // The second floor finishes only the goal of two dungeon runs.
    assert_eq!(second.len(), 1, "{second:?}");
    assert!(second[0].starts_with("活动任务「秘境历练」完成"), "{second:?}");
    assert_eq!(player.gold, gold_before + 10_000 + 120_000);
    let grants: Vec<_> = player
        .welfare
        .pending_grants
        .iter()
        .map(|grant| grant.source.as_str())
        .collect();
    assert_eq!(
        grants,
        ["tower", "dungeon_runs"].map(|goal| format!("activity_task:daily/{goal}@{DAY}"))
    );
    let record = task_records(&player)
        .into_iter()
        .find(|record| record.id == "activity:daily/tower")
        .unwrap();
    assert_eq!(record.status, TaskLifecycleStatus::Completed);
    assert_eq!(record.activity_map, "杭州城");
}

#[test]
fn a_trial_run_counts_only_for_its_own_goal() {
    // Arrange
    let mut player = player_with_goals();

    // Act
    let messages = activity::record(
        &mut player,
        display(),
        granting_items(),
        ActivityEvent::trial_run(xlqy3_shared::pet_mount::Trial::WindTerrace),
        DAY,
    );

    // Assert
    assert_eq!(messages.len(), 1);
    assert!(goal(&player, "daily/wind_terrace").completed);
    assert_eq!(goal(&player, "daily/beast_valley").progress, 0);
}

#[test]
fn the_ambassador_rows_follow_the_state_of_each_task() {
    // Arrange
    let mut player = player();
    choose(&mut player, 2);
    player.afk.daily.kill_picks = 1;

    // Act
    let offers = activity::offers(&player, Some(catalogue()), display(), DAY);

    // Assert
    let rows: Vec<_> = offers.iter().map(|o| (o.id.as_str(), o.label.as_str())).collect();
    assert_eq!(
        rows,
        [
            ("activity:commission/1", "接取：每日任务：击败野狗"),
            ("daily:deliver/2", "交付：铁矿石×10"),
            ("daily:pick/0-1", "自选奖励：强化宝石×1"),
            ("daily:pick/0-2", "自选奖励：兽魂石×1"),
            ("daily:pick/0-3", "自选奖励：精致升级宝石×3"),
        ]
    );
}

#[test]
fn the_ambassador_hands_in_materials_and_pays_the_picked_reward() {
    // Arrange
    let mut player = player();
    player.inventory.bag[0] = Some(granting_items().new_slot("铁矿石", 10).unwrap());
    choose(&mut player, 2);

    // Act
    let delivered = activity::accept(&mut player, &context(), "daily:deliver/2");
    let picked = activity::accept(&mut player, &context(), "daily:pick/2-1");

    // Assert
    assert!(delivered.unwrap().starts_with("「每日任务：上交铁矿石」完成"));
    assert_eq!(picked.unwrap(), "领取自选奖励：强化宝石×2");
    assert_eq!(crate::pet_mount::bag_count(&player, "铁矿石", DAY), 0);
    assert_eq!(crate::pet_mount::bag_count(&player, "强化宝石", DAY), 2);
}

#[test]
fn malformed_ambassador_rows_are_refused() {
    for id in ["activity:commission/0", "activity:commission/9", "daily:deliver/x", "daily:pick/1", "x"] {
        // Arrange
        let mut player = player();
        let before = player.clone();

        // Act
        let result = activity::accept(&mut player, &context(), id);

        // Assert
        assert!(result.is_err(), "{id}");
        assert_eq!(player.afk, before.afk, "{id}");
    }
}

#[test]
fn abandoning_a_daily_task_returns_it_to_the_options() {
    // Arrange
    let mut player = player();
    choose(&mut player, 1);
    commissions::record_kill(&mut player, &context(), "野狗", 0, "仙霞岭");
    let revision = task_records(&player)[0].revision;

    // Act
    let result = activity::abandon(&mut player, "activity:commission/1", revision);

    // Assert
    assert_eq!(result.unwrap(), "已退掉「每日任务：击败野狗」，可以换别的任务。");
    let task = &player.afk.daily.tasks[0];
    assert!(!task.chosen);
    assert_eq!(task.progress, 0);
    assert!(task_records(&player).is_empty());
}

#[test]
fn abandoning_with_a_stale_revision_is_refused() {
    // Arrange
    let mut player = player();
    choose(&mut player, 1);
    let revision = player.afk.daily.tasks[0].revision;

    // Act
    let result = activity::abandon(&mut player, "activity:commission/1", revision + 1);

    // Assert
    assert!(result.is_err());
    assert!(player.afk.daily.tasks[0].chosen);
}

#[test]
fn a_goal_that_runs_by_itself_cannot_be_abandoned() {
    // Arrange
    let mut player = player_with_goals();
    let revision = goal(&player, "daily/tower").revision;

    // Act
    let result = activity::abandon(&mut player, "activity:daily/tower", revision);

    // Assert
    assert!(result.is_err());
    assert_eq!(player.afk.activities.len(), ALL_GOALS.len());
}

#[test]
fn the_next_day_restarts_daily_goals_but_keeps_the_weekly_one() {
    // Arrange
    let mut player = player_with_goals();
    activity::record(
        &mut player,
        display(),
        granting_items(),
        ActivityEvent::TowerFloorClear,
        DAY,
    );
    let weekly = goal(&player, "weekly/active").clone();
    let seq_before = player.task_state.transition_seq;

    // Act
    let (changed, _) =
        activity::refresh(&mut player, display(), &ItemCatalogue::default(), DAY + 1);

    // Assert
    assert!(changed);
    assert!(player.task_state.transition_seq > seq_before);
    let tower = goal(&player, "daily/tower");
    assert_eq!((tower.period, tower.completed), (DAY + 1, false));
    assert_eq!(goal(&player, "weekly/active"), &weekly);
}

#[test]
fn monday_restarts_the_weekly_goal() {
    // Arrange
    let mut player = player_with_goals();
    let monday = crate::rewards::week_of(DAY) + 7;

    // Act
    activity::refresh(&mut player, display(), &ItemCatalogue::default(), monday);

    // Assert
    let weekly = goal(&player, "weekly/active");
    assert_eq!((weekly.period, weekly.progress, weekly.completed), (monday, 0, false));
}

#[test]
fn the_weekly_goal_follows_week_activity_and_completes_when_reached() {
    // Arrange
    let mut player = player();
    player.welfare.week_points = 120;
    activity::refresh(&mut player, display(), granting_items(), DAY);
    let progress_at_start = goal(&player, "weekly/active").progress;
    player.welfare.week_points = 320;

    // Act
    let (_, messages) = activity::refresh(&mut player, display(), granting_items(), DAY);

    // Assert
    assert_eq!(progress_at_start, 120);
    let weekly = goal(&player, "weekly/active");
    assert_eq!((weekly.progress, weekly.completed), (300, true));
    assert_eq!(messages.len(), 1);
    assert!(player
        .welfare
        .pending_grants
        .iter()
        .any(|grant| grant.source.starts_with("activity_task:weekly/active@")));
}

#[test]
fn rolling_a_new_day_clears_yesterdays_picked_tasks_from_the_log() {
    // Arrange
    let mut player = player();
    choose(&mut player, 1);
    let seq_before = player.task_state.transition_seq;
    let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(7);

    // Act
    commissions::roll(&mut player, catalogue(), DAY + 1, &mut rng);

    // Assert
    assert!(player.task_state.transition_seq > seq_before);
    assert!(task_records(&player).is_empty());
    assert_eq!(player.afk.daily.picked(), 0);
}

#[test]
fn english_sessions_get_translated_activity_task_text() {
    // Arrange
    let mut player = player_with_goals();
    choose(&mut player, 1);
    choose(&mut player, 2);
    let frame = encode_s2c(&crate::task_state::snapshot(
        &player,
        &crate::world::test_game_data(),
    ));

    // Act
    let localized = decode_s2c(&localize_frame(Locale::En, frame)).unwrap();

    // Assert
    let S2cMsg::TaskSnapshot { records, .. } = localized else {
        panic!("not a task snapshot");
    };
    let record = &records[0];
    assert_eq!(record.title, "Daily Task: Defeat Wild Dog");
    assert_eq!(record.task_type, "Activity Quest");
    assert_eq!(record.requirement_text, "Go to Xianxia Ridge and defeat Wild Dog x2");
    // `元神×{}` / `仙币×{}` win over the shorter `元神{}` / `仙币{}` (ASCII `x`).
    assert_eq!(
        record.reward_text,
        "Numen x80, Coins x15000, Random Attribute Gem x1"
    );
    for record in &records {
        for text in [&record.title, &record.requirement_text, &record.description] {
            assert!(!xlqy3_shared::i18n::text::contains_cjk(text), "{text}");
        }
    }
}

#[test]
fn elites_of_central_china_count_for_their_goal_and_pay_once() {
    // Arrange
    let mut player = player_with_goals();
    let kill = |player: &mut PlayerState, class, map| {
        activity::record_kill(player, &context(), "狼妖", class, map)
    };
    let gold_before = player.gold;

    // Act
    for (class, map) in [(0, "武当山"), (3, "武当山"), (1, "仙霞岭")] {
        assert!(kill(&mut player, class, map).is_empty());
    }
    let ignored = goal(&player, "daily/central_elites").progress;
    let messages: Vec<String> =
        (0..12).flat_map(|n| kill(&mut player, 1 + n % 2, "武当山")).collect();

    // Assert
    assert_eq!(ignored, 0);
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("天兽令×1"), "{messages:?}");
    assert!(goal(&player, "daily/central_elites").completed);
    assert_eq!(player.gold, gold_before + 180_000);
}

#[test]
fn any_two_dungeon_runs_finish_the_dungeon_goal() {
    // Arrange
    let mut player = player_with_goals();
    let items = granting_items();

    // Act
    for event in [ActivityEvent::TowerFloorClear, ActivityEvent::WindTerraceRun] {
        activity::record(&mut player, display(), items, event, DAY);
    }

    // Assert
    assert!(goal(&player, "daily/dungeon_runs").completed);
    assert!(goal(&player, "daily/tower").completed);
    assert!(!goal(&player, "daily/beast_valley").completed);
}

#[test]
fn a_world_boss_counts_for_the_week() {
    // Arrange
    let mut player = player_with_goals();

    // Act
    activity::record_kill(&mut player, &context(), "武当魔尊", 4, "武当山");

    // Assert
    assert_eq!(goal(&player, "weekly/world_bosses").progress, 1);
}

#[test]
fn the_materials_of_a_goal_are_handed_in_at_the_ambassador_once() {
    // Arrange
    const ROW: &str = "daily:goal/daily/east_materials";
    let mut player = player_with_goals();
    let mut ore = granting_items().new_slot("一级矿藏", 1).unwrap();
    ore.quantity = 25;
    player.inventory.bag[0] = Some(ore);
    let offered = |player: &PlayerState| {
        let offers = activity::offers(player, Some(catalogue()), display(), DAY);
        offers.into_iter().find(|offer| offer.id == ROW).map(|offer| offer.label)
    };
    let before = offered(&player);
    let gold_before = player.gold;

    // Act
    let first = activity::accept(&mut player, &context(), ROW);
    let second = activity::accept(&mut player, &context(), ROW);

    // Assert
    assert_eq!(before.as_deref(), Some("交付：一级矿藏×20"));
    assert!(first.unwrap().contains("天兽令×1"));
    assert!(second.is_err());
    assert_eq!(offered(&player), None);
    assert_eq!(crate::pet_mount::bag_count(&player, "一级矿藏", DAY), 5);
    assert_eq!(crate::pet_mount::bag_count(&player, "天兽令", DAY), 1);
    assert_eq!(player.gold, gold_before + 150_000);
}

#[test]
fn too_few_materials_change_nothing() {
    // Arrange
    let mut player = player_with_goals();
    player.inventory.bag[0] = Some(granting_items().new_slot("一级矿藏", 5).unwrap());
    let before = player.clone();

    // Act
    let refused = activity::accept(&mut player, &context(), "daily:goal/daily/east_materials");

    // Assert
    assert!(refused.unwrap_err().contains("背包里有5个能交的，需要20个"));
    assert_eq!(player.inventory.bag, before.inventory.bag);
    assert_eq!(player.afk, before.afk);
}
