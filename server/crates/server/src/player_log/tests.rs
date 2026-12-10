use std::path::Path;
use std::time::Instant;

use super::watch::GOLD_NOTE_MIN;
use super::*;
use crate::direct_trade::{exchange, DirectTradeSession};
use crate::items::ItemCatalogue;
use xlqy3_shared::models::{C2sMsg, TaskLifecycleRecord, TaskLifecycleStatus};
use xlqy3_shared::player_log::{PlayerLogCategory, PlayerLogKind, CAPACITY, CURRENCY_GOLD};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

fn player() -> PlayerState {
    PlayerState {
        name: "日志".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 10,
            ..Default::default()
        },
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 1_000,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

fn kinds(player: &PlayerState) -> Vec<PlayerLogKind> {
    player.event_log.entries().map(|entry| entry.kind).collect()
}

fn task(status: TaskLifecycleStatus, completions: u32) -> TaskLifecycleRecord {
    TaskLifecycleRecord {
        id: "t1".into(),
        title: "初入江湖".into(),
        status,
        completion_count: completions,
        ..TaskLifecycleRecord::default()
    }
}

#[test]
fn record_caps_the_durable_log_at_one_thousand_entries() {
    // Arrange
    let mut player = player();

    // Act
    for _ in 0..CAPACITY + 7 {
        record(&mut player, PlayerLogEntry::died("杭州城"));
    }

    // Assert
    assert_eq!(player.event_log.len(), CAPACITY);
    assert_eq!(player.event_log.last_seq(), (CAPACITY + 7) as u64);
}

#[test]
fn watch_logs_player_level_up_once() {
    // Arrange
    let mut player = player();
    let mut watch = PlayerLogWatch::new(&player);
    player.progress.level = 12;

    // Act
    watch.observe(&mut player);
    watch.observe(&mut player);

    // Assert
    assert_eq!(kinds(&player), [PlayerLogKind::PlayerLevelUp]);
    let entry = player.event_log.entries().next().unwrap();
    assert_eq!((entry.before, entry.after), (10, 12));
}

#[test]
fn watch_logs_pet_level_up() {
    // Arrange
    let catalogue =
        ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")).unwrap();
    let mut player = player();
    let mut pet = catalogue.new_slot("小还丹", 1).unwrap();
    pet.pet_name = "小狐狸".into();
    pet.pet_level = 3;
    player.inventory.equip[9] = Some(pet);
    let mut watch = PlayerLogWatch::new(&player);
    player.inventory.equip[9].as_mut().unwrap().pet_level = 4;

    // Act
    watch.observe(&mut player);

    // Assert
    let entry = player.event_log.entries().next().unwrap();
    assert_eq!(entry.kind, PlayerLogKind::PetLevelUp);
    assert_eq!(entry.text(), "宠物小狐狸升到了4级");
}

#[test]
fn watch_logs_death_on_the_current_map() {
    // Arrange
    let mut player = player();
    let mut watch = PlayerLogWatch::new(&player);
    player.actor.dead = true;

    // Act
    watch.observe(&mut player);

    // Assert
    let entry = player.event_log.entries().next().unwrap();
    assert_eq!(entry.cat, PlayerLogCategory::Death);
    assert_eq!(entry.text(), "在杭州城死亡");
}

#[test]
fn watch_logs_quest_accept_then_complete() {
    // Arrange
    let mut player = player();
    let mut watch = PlayerLogWatch::new(&player);
    player
        .quests
        .task_state
        .records
        .insert("t1".into(), task(TaskLifecycleStatus::Active, 0));
    player.quests.task_state.transition_seq = 1;
    watch.observe(&mut player);
    player
        .quests
        .task_state
        .records
        .insert("t1".into(), task(TaskLifecycleStatus::Completed, 1));
    player.quests.task_state.transition_seq = 2;

    // Act
    watch.observe(&mut player);

    // Assert
    assert_eq!(
        kinds(&player),
        [PlayerLogKind::QuestAccepted, PlayerLogKind::QuestCompleted]
    );
    assert_eq!(
        player.event_log.entries().last().unwrap().text(),
        "完成了任务「初入江湖」"
    );
}

#[test]
fn watch_logs_unexplained_gold_changes_of_note_only() {
    // Arrange
    let mut player = player();
    let mut watch = PlayerLogWatch::new(&player);
    player.wallet.gold += (GOLD_NOTE_MIN - 1) as u64;
    watch.observe(&mut player);
    player.wallet.gold += 500;

    // Act
    watch.observe(&mut player);

    // Assert
    assert_eq!(kinds(&player), [PlayerLogKind::GoldChanged]);
    let entry = player.event_log.entries().next().unwrap();
    assert_eq!(entry.gold_delta, 500);
    assert_eq!(entry.amount, player.wallet.gold as i64);
}

#[test]
fn watch_does_not_repeat_gold_a_typed_entry_explains() {
    // Arrange
    let mut player = player();
    let mut watch = PlayerLogWatch::new(&player);
    player.wallet.gold -= 300;
    record(
        &mut player,
        PlayerLogEntry::shop(true, "金创药", 3, 300, CURRENCY_GOLD),
    );

    // Act
    watch.observe(&mut player);

    // Assert
    assert_eq!(kinds(&player), [PlayerLogKind::ShopBuy]);
}

#[test]
fn watch_logs_assistant_start_and_stop() {
    // Arrange
    let mut player = player();
    let mut watch = PlayerLogWatch::new(&player);
    watch.observe(&mut player);
    player.inventory.source_receipt_context.assistant_running = true;
    watch.observe(&mut player);
    player.inventory.source_receipt_context.assistant_running = false;

    // Act
    watch.observe(&mut player);

    // Assert
    assert_eq!(
        kinds(&player),
        [
            PlayerLogKind::AssistantStarted,
            PlayerLogKind::AssistantStopped
        ]
    );
}

#[test]
fn a_running_assistant_found_at_session_start_is_not_a_new_start() {
    // Arrange
    let mut player = player();
    let mut watch = PlayerLogWatch::new(&player);
    player.inventory.source_receipt_context.assistant_running = true;

    // Act
    watch.observe(&mut player);

    // Assert
    assert!(player.event_log.is_empty());
}

#[test]
fn item_receipts_are_logged_once_and_absorbed_ones_are_skipped() {
    // Arrange
    let mut player = player();
    let mut watch = PlayerLogWatch::new(&player);
    crate::inventory::record_source_item_receipt(&mut player.inventory, "莲花", 2);
    record(&mut player, PlayerLogEntry::pickup("莲花", "", 2));
    absorb_receipts(&mut player);
    crate::inventory::record_source_item_receipt(&mut player.inventory, "任务奖励", 1);

    // Act
    watch.observe(&mut player);
    let receipts = player.inventory.source_item_receipts.clone();
    log_receipts(&mut player, &receipts);

    // Assert
    assert_eq!(
        kinds(&player),
        [PlayerLogKind::Pickup, PlayerLogKind::ItemGained]
    );
    assert_eq!(
        player.event_log.entries().last().unwrap().text(),
        "获得了任务奖励"
    );
    assert_eq!(player.inventory.source_item_receipts.len(), 2);
}

#[test]
fn take_append_pushes_each_committed_entry_once() {
    // Arrange
    let mut player = player();
    record(&mut player, PlayerLogEntry::died("杭州城"));
    let mut watch = PlayerLogWatch::new(&player);
    record(&mut player, PlayerLogEntry::kill("野猪", "杭州城", 30));

    // Act
    let first = watch.take_append(&player);
    let second = watch.take_append(&player);

    // Assert
    let frame = first.expect("one new entry");
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame).unwrap();
    let entries = wrapper
        .msg_as_s2c_player_log_append()
        .unwrap()
        .entries()
        .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries.get(0).seq(), 2);
    assert!(second.is_none());
}

#[test]
fn page_request_is_answered_and_other_messages_pass_through() {
    // Arrange
    let mut player = player();
    record(&mut player, PlayerLogEntry::kill("野猪", "杭州城", 30));
    let mut limiter = LogRequestLimiter::new();
    let request = C2sMsg::PlayerLogRequest {
        before_seq: 0,
        limit: 10,
        category: PlayerLogCategory::Combat,
    };

    // Act
    let page = limiter.answer(&request, &player);
    let other = limiter.answer(&C2sMsg::Sit, &player);

    // Assert
    let frame = page.expect("page frame");
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame).unwrap();
    let page = wrapper.msg_as_s2c_player_log_page().unwrap();
    assert_eq!(page.entries().unwrap().len(), 1);
    assert!(!page.throttled());
    assert!(other.is_none());
}

#[test]
fn request_flood_gets_throttled_pages() {
    // Arrange
    let player = player();
    let start = Instant::now();
    let mut limiter = LogRequestLimiter::starting_at(start);
    let request = C2sMsg::PlayerLogRequest {
        before_seq: 0,
        limit: 0,
        category: PlayerLogCategory::All,
    };

    // Act
    let frames: Vec<_> = (0..21)
        .map(|_| limiter.answer_at(&request, &player, start).unwrap())
        .collect();

    // Assert
    let throttled = |frame: &[u8]| {
        flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame)
            .unwrap()
            .msg_as_s2c_player_log_page()
            .unwrap()
            .throttled()
    };
    assert!(!throttled(&frames[19]));
    assert!(throttled(&frames[20]));
}

#[test]
fn direct_trade_logs_items_and_gold_for_both_sides() {
    // Arrange
    let catalogue =
        ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")).unwrap();
    let mut left = PlayerState {
        name: "left".into(),
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 1_000,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let mut right = PlayerState {
        name: "right".into(),
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 500,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    left.inventory.bag[0] = Some(catalogue.new_slot("小还丹", 5).unwrap());
    let mut session = DirectTradeSession::new("trade/log".into(), "left".into(), "right".into());
    session.left.offers[0] = left.inventory.bag[0].clone();
    session.right.gold = 50;
    for side in [&mut session.left, &mut session.right] {
        side.locked = true;
        side.confirmed = true;
    }

    // Act
    exchange(&mut left, &mut right, &session, &catalogue, 20_000).unwrap();

    // Assert
    let texts = |player: &PlayerState| {
        player
            .event_log
            .entries()
            .map(|e| e.text())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        texts(&left),
        ["交易给right：小还丹×5", "与right交易，金钱+50"]
    );
    assert_eq!(
        texts(&right),
        ["从left处交易获得小还丹×5", "与left交易，金钱-50"]
    );
}

#[test]
fn watch_logs_the_assistant_stop_reason() {
    // Arrange
    let mut player = player();
    let mut watch = PlayerLogWatch::new(&player);
    player.inventory.source_receipt_context.assistant_running = true;
    watch.observe(&mut player);
    player.inventory.source_receipt_context.assistant_running = true;
    watch.observe(&mut player);
    player.inventory.source_receipt_context.assistant_running = false;
    player
        .inventory
        .source_receipt_context
        .assistant_stop_reason = xlqy3_shared::models::AssistantRuntimeStopReason::UserRequested;

    // Act
    watch.observe(&mut player);

    // Assert
    let entry = player.event_log.entries().last().unwrap();
    assert_eq!(entry.kind, PlayerLogKind::AssistantStopped);
    assert_eq!(entry.text(), "停止挂机（仙侣助手）：用户停止");
}

#[test]
fn watch_skips_a_death_a_hook_already_logged_with_its_killer() {
    // Arrange
    let mut player = player();
    let mut watch = PlayerLogWatch::new(&player);
    killed_by(
        &mut player,
        "野猪王",
        xlqy3_shared::player_log::KILLER_MONSTER,
    );
    player.actor.dead = true;

    // Act
    watch.observe(&mut player);

    // Assert
    assert_eq!(kinds(&player), [PlayerLogKind::Died]);
    assert_eq!(
        player.event_log.entries().next().unwrap().text(),
        "在杭州城被野猪王击败"
    );
}
