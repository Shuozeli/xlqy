//! 活动任务: accept, progress, completion, abandon, reset and the task log
//! projection (`afk::activity`).
#![cfg(test)]

use xlqy3_shared::afk::{Commission, CommissionKind};
use xlqy3_shared::encode::{decode_s2c, encode_s2c};
use xlqy3_shared::i18n::{outbound::localize_frame, Locale};
use xlqy3_shared::models::{PlayerState, S2cMsg, TaskLifecycleStatus, TaskObjectiveKind};

use super::activity;
use super::commissions;
use super::declaration::ActivityEvent;
use crate::items::ItemCatalogue;

/// The production goal rules (`GameData::goals` of a test world).
fn goal_rules() -> Option<&'static crate::goals::GoalRules> {
    Some(crate::goals::test_rules())
}

/// A server-local day number (2025-11-14).
const DAY: i32 = 20_406;

fn open_all(_: ActivityEvent) -> bool {
    true
}

fn commission() -> Commission {
    Commission {
        id: "kill/仙霞岭/野狗".into(),
        kind: CommissionKind::Kill,
        target: "野狗".into(),
        map: "仙霞岭".into(),
        required: 30,
        progress: 0,
        accepted: false,
        completed: false,
        revision: 0,
    }
}

fn player() -> PlayerState {
    let mut player = PlayerState {
        name: "活动任务测试".into(),
        progress: xlqy3_shared::models::PlayerProgress {
            level: 30,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.afk.commission_day = DAY;
    player.afk.commissions = vec![commission()];
    player.welfare.day = DAY;
    player.welfare.week = crate::rewards::week_of(DAY);
    player
}

/// The production item catalogue: rewards now include a rolled 随机属性宝石,
/// which the grant only accepts for catalogue items.
fn granting_items() -> &'static ItemCatalogue {
    crate::pet_mount::test_items()
}

fn commission_catalogue() -> super::declaration::CommissionCatalogue {
    super::declaration::production_for_tests(&ItemCatalogue::default())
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
    let ids: Vec<_> = catalogue
        .tasks
        .iter()
        .map(|task| task.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "daily/tower",
            "daily/beast_valley",
            "daily/wind_terrace",
            "weekly/active"
        ]
    );
}

#[test]
fn unknown_activity_declaration_version_fails_closed() {
    // Arrange
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../data/afk/activity_tasks.json");
    let raw =
        std::fs::read_to_string(path)
            .unwrap()
            .replacen("\"version\": 1", "\"version\": 2", 1);

    // Act
    let result = super::declaration::ActivityCatalogue::parse(&raw, &ItemCatalogue::default());

    // Assert
    assert!(result.is_err());
}

#[test]
fn accepting_a_commission_puts_an_activity_task_in_the_task_log() {
    // Arrange
    let mut player = player();
    let seq_before = player.quests.task_state.transition_seq;

    // Act
    let title = activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "commission/kill/仙霞岭/野狗",
        DAY,
        open_all,
    );

    // Assert
    assert_eq!(title.as_deref(), Ok("每日委托：击败野狗"));
    assert!(player.quests.task_state.transition_seq > seq_before);
    let records = task_records(&player);
    let record = records
        .iter()
        .find(|record| record.id == "activity:commission/kill/仙霞岭/野狗")
        .expect("activity row");
    assert!(record.activity);
    assert_eq!(record.status, TaskLifecycleStatus::Active);
    assert_eq!(record.task_type, "活动任务");
    assert_eq!(record.npc_names, ["活动大使"]);
    assert_eq!(record.activity_map, "仙霞岭");
    assert_eq!(record.requirement_text, "到仙霞岭击败野狗，共30只");
    assert_eq!(record.reward_text, "元神×30、仙币×10000、随机属性宝石×1");
    let objective = &task_objectives(&player)[0];
    assert_eq!(objective.kind, TaskObjectiveKind::Kill);
    assert_eq!(
        (
            objective.target.as_str(),
            objective.progress,
            objective.required
        ),
        ("野狗", 0, 30)
    );
}

#[test]
fn a_kill_on_the_commission_map_advances_the_task_log_progress() {
    // Arrange
    let mut player = player();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "commission/kill/仙霞岭/野狗",
        DAY,
        open_all,
    )
    .unwrap();
    let revision_before = player.afk.commissions[0].revision;

    // Act
    commissions::record_kill(
        &mut player,
        &commission_catalogue(),
        &ItemCatalogue::default(),
        goal_rules(),
        "野狗",
        "仙霞岭",
        DAY,
    );

    // Assert
    let objective = &task_objectives(&player)[0];
    assert_eq!((objective.progress, objective.required), (1, 30));
    let record = &task_records(&player)[0];
    assert!(record.revision > revision_before);
    assert_eq!(record.revision, objective.revision);
}

#[test]
fn reaching_the_commission_count_completes_it_and_grants_once() {
    // Arrange
    let mut player = player();
    player.afk.commissions[0].required = 2;
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "commission/kill/仙霞岭/野狗",
        DAY,
        open_all,
    )
    .unwrap();
    let mut catalogue = commission_catalogue();
    catalogue.tiers[0].entries[0].count = 2;
    let items = granting_items();
    let numen_before = player.progress.numen;

    // Act
    for _ in 0..4 {
        commissions::record_kill(
            &mut player,
            &catalogue,
            items,
            goal_rules(),
            "野狗",
            "仙霞岭",
            DAY,
        );
    }

    // Assert
    assert_eq!(
        task_records(&player)[0].status,
        TaskLifecycleStatus::Completed
    );
    assert_eq!(player.progress.numen, numen_before + 30);
    let ledger: Vec<_> = player
        .welfare
        .pending_grants
        .iter()
        .filter(|grant| grant.source.starts_with("daily_commission:"))
        .collect();
    assert_eq!(ledger.len(), 1);
}

#[test]
fn a_tower_goal_counts_real_clears_and_grants_its_reward_once() {
    // Arrange
    let mut player = player();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "daily/tower",
        DAY,
        open_all,
    )
    .unwrap();
    let gold_before = player.wallet.gold;

    // Act
    let first = activity::record(
        &mut player,
        Some(crate::afk::activity::test_display()),
        granting_items(),
        ActivityEvent::TowerFloorClear,
        DAY,
    );
    let second = activity::record(
        &mut player,
        Some(crate::afk::activity::test_display()),
        granting_items(),
        ActivityEvent::TowerFloorClear,
        DAY,
    );

    // Assert
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(
        first[0].starts_with("活动任务「每日通天塔」完成"),
        "{first:?}"
    );
    assert!(second.is_empty());
    assert_eq!(player.wallet.gold, gold_before + 10_000);
    let grants: Vec<_> = player
        .welfare
        .pending_grants
        .iter()
        .map(|grant| grant.source.as_str())
        .collect();
    assert_eq!(grants, [format!("activity_task:daily/tower@{DAY}")]);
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
    let mut player = player();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "daily/beast_valley",
        DAY,
        open_all,
    )
    .unwrap();

    // Act
    let messages = activity::record(
        &mut player,
        Some(crate::afk::activity::test_display()),
        &ItemCatalogue::default(),
        ActivityEvent::trial_run(xlqy3_shared::pet_mount::Trial::WindTerrace),
        DAY,
    );

    // Assert
    assert!(messages.is_empty());
    assert_eq!(player.afk.activities[0].progress, 0);
}

#[test]
fn accepted_activities_are_no_longer_offered() {
    // Arrange
    let mut player = player();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "commission/kill/仙霞岭/野狗",
        DAY,
        open_all,
    )
    .unwrap();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "daily/tower",
        DAY,
        open_all,
    )
    .unwrap();

    // Act
    let offers = activity::offers(
        &player,
        Some(crate::afk::activity::test_display()),
        DAY,
        open_all,
    );

    // Assert
    let keys: Vec<_> = offers.iter().map(|offer| offer.key.as_str()).collect();
    assert_eq!(
        keys,
        ["daily/beast_valley", "daily/wind_terrace", "weekly/active"]
    );
    assert_eq!(offers[0].label, "接取：每日灵兽谷");
}

#[test]
fn a_closed_system_is_neither_offered_nor_accepted() {
    // Arrange
    let mut player = player();
    let only_weekly = |event| event == ActivityEvent::WeekActivity;

    // Act
    let offers = activity::offers(
        &player,
        Some(crate::afk::activity::test_display()),
        DAY,
        only_weekly,
    );
    let accepted = activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "daily/tower",
        DAY,
        only_weekly,
    );

    // Assert
    assert!(offers.iter().all(|offer| offer.key != "daily/tower"));
    assert!(accepted.is_err());
}

#[test]
fn abandoning_a_commission_returns_it_to_the_ambassador() {
    // Arrange
    let mut player = player();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "commission/kill/仙霞岭/野狗",
        DAY,
        open_all,
    )
    .unwrap();
    player.afk.commissions[0].progress = 5;
    let revision = task_records(&player)[0].revision;

    // Act
    let result = activity::abandon(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "activity:commission/kill/仙霞岭/野狗",
        revision,
    );

    // Assert
    assert_eq!(result.unwrap(), "每日委托：击败野狗");
    assert!(!player.afk.commissions[0].accepted);
    assert_eq!(player.afk.commissions[0].progress, 0);
    assert!(task_records(&player).is_empty());
    assert_eq!(
        activity::offers(
            &player,
            Some(crate::afk::activity::test_display()),
            DAY,
            open_all
        )[0]
        .key,
        "commission/kill/仙霞岭/野狗"
    );
}

#[test]
fn abandoning_with_a_stale_revision_is_refused() {
    // Arrange
    let mut player = player();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "daily/tower",
        DAY,
        open_all,
    )
    .unwrap();
    let revision = player.afk.activities[0].revision;

    // Act
    let result = activity::abandon(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "activity:daily/tower",
        revision + 1,
    );

    // Assert
    assert!(result.is_err());
    assert_eq!(player.afk.activities.len(), 1);
}

#[test]
fn a_completed_goal_cannot_be_abandoned() {
    // Arrange
    let mut player = player();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "daily/tower",
        DAY,
        open_all,
    )
    .unwrap();
    activity::record(
        &mut player,
        Some(crate::afk::activity::test_display()),
        granting_items(),
        ActivityEvent::TowerFloorClear,
        DAY,
    );
    let revision = player.afk.activities[0].revision;

    // Act
    let result = activity::abandon(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "activity:daily/tower",
        revision,
    );

    // Assert
    assert!(result.is_err());
    assert!(player.afk.activities[0].completed);
}

#[test]
fn the_next_day_removes_daily_goals_but_keeps_the_weekly_one() {
    // Arrange
    let mut player = player();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "daily/tower",
        DAY,
        open_all,
    )
    .unwrap();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "weekly/active",
        DAY,
        open_all,
    )
    .unwrap();
    let seq_before = player.quests.task_state.transition_seq;

    // Act
    let (changed, _) = activity::refresh(
        &mut player,
        Some(crate::afk::activity::test_display()),
        &ItemCatalogue::default(),
        DAY + 1,
    );

    // Assert
    assert!(changed);
    assert!(player.quests.task_state.transition_seq > seq_before);
    let ids: Vec<_> = player
        .afk
        .activities
        .iter()
        .map(|task| task.id.as_str())
        .collect();
    assert_eq!(ids, ["weekly/active"]);
}

#[test]
fn monday_removes_last_weeks_goal() {
    // Arrange
    let mut player = player();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "weekly/active",
        DAY,
        open_all,
    )
    .unwrap();
    let monday = crate::rewards::week_of(DAY) + 7;

    // Act
    activity::refresh(
        &mut player,
        Some(crate::afk::activity::test_display()),
        &ItemCatalogue::default(),
        monday,
    );

    // Assert
    assert!(player.afk.activities.is_empty());
}

#[test]
fn the_weekly_goal_follows_week_activity_and_completes_when_reached() {
    // Arrange
    let mut player = player();
    player.welfare.week_points = 120;
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "weekly/active",
        DAY,
        open_all,
    )
    .unwrap();
    let progress_on_accept = player.afk.activities[0].progress;
    player.welfare.week_points = 320;

    // Act
    let (_, messages) = activity::refresh(
        &mut player,
        Some(crate::afk::activity::test_display()),
        &ItemCatalogue::default(),
        DAY,
    );

    // Assert
    assert_eq!(progress_on_accept, 120);
    assert_eq!(player.afk.activities[0].progress, 300);
    assert!(player.afk.activities[0].completed);
    assert_eq!(messages.len(), 1);
    assert!(player
        .welfare
        .pending_grants
        .iter()
        .any(|grant| grant.source.starts_with("activity_task:weekly/active@")));
}

#[test]
fn rolling_a_new_day_clears_yesterdays_accepted_commissions_from_the_log() {
    // Arrange
    let mut player = player();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "commission/kill/仙霞岭/野狗",
        DAY,
        open_all,
    )
    .unwrap();
    let seq_before = player.quests.task_state.transition_seq;
    let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(7);

    // Act
    commissions::roll(
        &mut player,
        &commission_catalogue(),
        DAY + 1,
        &mut rng,
        |_| false,
    );

    // Assert
    assert!(player.quests.task_state.transition_seq > seq_before);
    assert!(task_records(&player).iter().all(|record| !record.activity));
    assert!(player.afk.commissions.iter().all(|c| !c.accepted));
}

#[test]
fn english_sessions_get_translated_activity_task_text() {
    // Arrange
    let mut player = player();
    activity::accept(
        &mut player,
        Some(crate::afk::activity::test_display()),
        "commission/kill/仙霞岭/野狗",
        DAY,
        open_all,
    )
    .unwrap();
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
    assert_eq!(record.title, "Daily Commission: Defeat Wild Dog");
    assert_eq!(record.task_type, "Activity Quest");
    assert_eq!(
        record.requirement_text,
        "Go to Xianxia Ridge and defeat Wild Dog x30"
    );
    // `元神×{}` / `仙币×{}` win over the shorter `元神{}` / `仙币{}` (ASCII `x`).
    assert_eq!(
        record.reward_text,
        "Numen x30, Coins x10000, Random Attribute Gem x1"
    );
    assert!(!xlqy3_shared::i18n::text::contains_cjk(&record.description));
}
