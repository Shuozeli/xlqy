//! GM operations commands through the session helpers.

use std::collections::HashMap;

use tokio::sync::mpsc;
use xlqy3_shared::models::{PlayerState, S2cMsg};
use xlqy3_shared::welfare::RewardGrant;

use super::*;
use crate::passability::PassabilityMap;
use crate::world::World;

const GM: &str = "运营官";

fn world() -> World {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"),
    )
    .expect("items");
    world
}

fn gm() -> PlayerState {
    PlayerState {
        name: GM.into(),
        conn: xlqy3_shared::models::ConnectionState {
            account_kind: 1,
            ..Default::default()
        },
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 100_000,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

fn texts(messages: &[S2cMsg]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|message| match message {
            S2cMsg::Chat { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn gold_grant(gold: i64) -> RewardGrant {
    RewardGrant {
        source: "sign_in".into(),
        day: 20_776,
        gold,
        ..RewardGrant::default()
    }
}

#[tokio::test]
async fn a_player_account_cannot_use_operations_commands() {
    // Arrange
    let world = crate::world::share(world());
    let mut player = PlayerState {
        name: "玩家".into(),
        ..PlayerState::default()
    };

    // Act
    let messages = command(&mut player, &world, " 活动 列表").await;

    // Assert
    assert_eq!(texts(&messages), ["只有GM账号可以使用运营命令"]);
}

#[tokio::test]
async fn ledger_lists_a_characters_rows_newest_first() {
    // Arrange
    let mut inner = world();
    inner.record_reward_grants("acct", "目标", vec![gold_grant(10), gold_grant(20)]);
    inner.record_reward_grants("acct", "别人", vec![gold_grant(30)]);
    let world = crate::world::share(inner);
    let mut player = gm();

    // Act
    let messages = command(&mut player, &world, " 账本 目标").await;

    // Assert
    let lines = texts(&messages);
    assert_eq!(lines.len(), 3);
    assert!(lines[1].starts_with("#2 ") && lines[1].contains("铜钱+20"));
    assert!(lines[2].starts_with("#1 "));
}

#[tokio::test]
async fn revoking_an_own_row_takes_it_back_and_records_a_reversal() {
    // Arrange
    let mut inner = world();
    inner.record_reward_grants("acct", GM, vec![gold_grant(10_000)]);
    let world = crate::world::share(inner);
    let mut player = gm();

    // Act
    let messages = command(&mut player, &world, " 撤销 运营官 1").await;

    // Assert
    assert!(texts(&messages)[0].starts_with("已撤销#1"));
    assert_eq!(player.wallet.gold, 90_000);
    assert_eq!(player.welfare.pending_grants[0].source, "revoke:1");
    assert_eq!(player.welfare.pending_grants[0].gold, -10_000);
}

#[tokio::test]
async fn a_revoked_row_cannot_be_revoked_twice() {
    // Arrange
    let mut inner = world();
    inner.record_reward_grants("acct", GM, vec![gold_grant(10_000)]);
    inner.record_reward_grants(
        "acct",
        GM,
        vec![RewardGrant {
            source: "revoke:1".into(),
            gold: -10_000,
            ..RewardGrant::default()
        }],
    );
    let world = crate::world::share(inner);
    let mut player = gm();

    // Act
    let messages = command(&mut player, &world, " 撤销 运营官 1").await;

    // Assert
    assert_eq!(texts(&messages), ["#1已经撤销过了"]);
    assert_eq!(player.wallet.gold, 100_000);
}

#[tokio::test]
async fn revoking_another_online_characters_row_goes_to_its_session() {
    // Arrange
    let mut inner = world();
    inner.record_reward_grants("acct", "目标", vec![gold_grant(500)]);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    inner.mailboxes.remote_recall.attach("目标".into(), sender);
    let world = crate::world::share(inner);
    let mut player = gm();

    // Act
    let messages = command(&mut player, &world, " 撤销 目标 1").await;

    // Assert
    assert_eq!(texts(&messages), ["已通知目标的会话撤销#1"]);
    let Ok(RemoteRecallSessionEvent::Operations(OperationsSessionEvent::Revoke { entry, by })) =
        receiver.try_recv()
    else {
        panic!("no revoke event");
    };
    assert_eq!((entry.gold, by.as_str()), (500, GM));
}

#[tokio::test]
async fn revoking_for_an_offline_character_is_refused() {
    // Arrange
    let mut inner = world();
    inner.record_reward_grants("acct", "离线", vec![gold_grant(500)]);
    let world = crate::world::share(inner);
    let mut player = gm();

    // Act
    let messages = command(&mut player, &world, " 撤销 离线 1").await;

    // Assert
    assert_eq!(texts(&messages), ["离线不在线，暂不能撤销（上线后再试）"]);
}

#[tokio::test]
async fn grant_to_all_reaches_every_online_session_and_applies_through_the_ledger() {
    // Arrange
    let mut inner = world();
    let (first, mut first_rx) = mpsc::unbounded_channel();
    let (second, mut second_rx) = mpsc::unbounded_channel();
    inner.mailboxes.remote_recall.attach("甲".into(), first);
    inner.mailboxes.remote_recall.attach("乙".into(), second);
    let world = crate::world::share(inner);
    let mut player = gm();
    let messages = command(&mut player, &world, " 全服奖励 元神 100").await;
    let Ok(RemoteRecallSessionEvent::Operations(event)) = first_rx.try_recv() else {
        panic!("no grant event");
    };
    let mut target = PlayerState {
        name: "甲".into(),
        ..PlayerState::default()
    };
    let numen = target.progress.numen;
    let mut revision = 0;
    let mut written = crate::session::Out::new();

    // Act
    deliver_event(
        "acct",
        &mut revision,
        &mut target,
        &world,
        &mut written,
        event,
    )
    .await
    .unwrap();

    // Assert
    assert!(texts(&messages)[0].contains("2个在线角色"));
    assert!(second_rx.try_recv().is_ok());
    assert_eq!(target.progress.numen - numen, 100);
    assert!(target.welfare.pending_grants[0]
        .source
        .starts_with("gm.grant_all:id="));
}

#[tokio::test]
async fn an_unknown_grant_item_is_refused() {
    // Arrange
    let world = crate::world::share(world());
    let mut player = gm();

    // Act
    let messages = command(&mut player, &world, " 全服奖励 物品 不存在的道具 1").await;

    // Assert
    assert!(texts(&messages)[0].starts_with("奖励无效"));
}

#[tokio::test]
async fn event_commands_start_and_stop_a_timed_event() {
    // Arrange
    let world = crate::world::share(world());
    let mut player = gm();

    // Act
    let started = command(&mut player, &world, " 活动 开始 七星洞二层").await;
    let running = world
        .lease()
        .await
        .event_overrides
        .get(&MinuteEvent::QiXingDong)
        .copied();
    let stopped = command(&mut player, &world, " 活动 结束 qi_xing_dong").await;
    let listed = command(&mut player, &world, " 活动 列表").await;

    // Assert
    assert_eq!(texts(&started), ["已开始活动「七星洞二层」"]);
    assert!(matches!(
        running,
        Some(operations::EventOverride::Started { .. })
    ));
    assert_eq!(texts(&stopped), ["已结束活动「七星洞二层」"]);
    assert_eq!(texts(&listed).len(), 1 + EVENTS.len());
}

#[tokio::test]
async fn ordinary_chat_is_not_an_operations_command() {
    // Arrange
    let world = crate::world::share(world());
    let mut player = gm();
    let mut written = crate::session::Out::new();

    // Act
    let handled = handle_chat_command(&mut player, &world, &mut written, "/运营商你好")
        .await
        .unwrap();

    // Assert
    assert!(!handled);
    assert!(written.is_empty());
}
