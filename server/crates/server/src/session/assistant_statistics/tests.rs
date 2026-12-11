use super::*;
use crate::assistant::{Config, Phase};

fn fixture() -> (PlayerState, Runtime) {
    let mut player = PlayerState::default();
    player.progress.exp = 100;
    player.progress.numen = 50;
    player.assistant_profile.config_revision = 3;
    let mut runtime = Runtime::default();
    runtime
        .start_at(
            7,
            0,
            Config {
                activities: vec![],
                attack_skills: vec![],
                support_skills: vec![],
            },
            500,
        )
        .unwrap();
    runtime.statistics.running_ms = 12_000;
    runtime.statistics.experience = -25;
    runtime.statistics.numen = 10;
    runtime.statistics.kills = 2;
    runtime.pending_navigation_id = Some(99);
    runtime.pending_action_id = Some(98);
    runtime.current_skill_id = "skill:55".into();
    (player, runtime)
}

fn clear(runtime: &Runtime) -> C2sMsg {
    C2sMsg::AssistantStatisticsClear {
        client_request_id: 42,
        run_id: runtime.run_id,
        expected_runtime_revision: runtime.revision,
        expected_statistics_sequence: runtime.presented_statistics().sequence,
    }
}

fn result(messages: &[S2cMsg]) -> AssistantControlResultKind {
    match &messages[0] {
        S2cMsg::AssistantControlResult {
            kind,
            client_request_id: 42,
            ..
        } => *kind,
        other => panic!("unexpected receipt: {other:?}"),
    }
}

#[test]
fn refresh_publishes_live_totals_without_mutating_running_actions() {
    // Arrange
    let (mut player, mut runtime) = fixture();
    let revision = runtime.revision;
    let request = C2sMsg::AssistantStatisticsRefresh {
        client_request_id: 42,
        run_id: runtime.run_id,
        expected_runtime_revision: revision,
    };
    // Act
    let messages = handle(&request, &mut player, &mut runtime).unwrap();
    // Assert
    assert_eq!(result(&messages), AssistantControlResultKind::Accepted);
    assert_eq!(runtime.presented_statistics().experience, -25);
    assert_eq!(runtime.presented_statistics().sequence, 1);
    assert_eq!(runtime.revision, revision);
    assert_eq!(runtime.pending_navigation_id, Some(99));
    assert_eq!(runtime.pending_action_id, Some(98));
    assert_eq!(runtime.current_skill_id, "skill:55");
    assert_eq!(
        player.assistant_profile.statistics.counters,
        runtime.export_statistics()
    );
    assert!(
        matches!(&messages[1], S2cMsg::AssistantSnapshot { statistics, .. } if statistics.sequence == 1)
    );
}

#[test]
fn clear_zeroes_totals_and_preserves_run_configuration_and_action_ownership() {
    // Arrange
    let (mut player, mut runtime) = fixture();
    let revision = runtime.revision;
    let config = player.assistant_profile.config.clone();
    let request = clear(&runtime);
    // Act
    let messages = handle(&request, &mut player, &mut runtime).unwrap();
    // Assert
    assert_eq!(result(&messages), AssistantControlResultKind::Accepted);
    assert_eq!(runtime.statistics, Default::default());
    assert_eq!(runtime.presented_statistics().sequence, 1);
    assert_eq!(runtime.run_id, 7);
    assert_eq!(runtime.revision, revision);
    assert_eq!(runtime.phase, Phase::Searching);
    assert_eq!(runtime.pending_navigation_id, Some(99));
    assert_eq!(runtime.pending_action_id, Some(98));
    assert_eq!(runtime.started_at_server_ms, 500);
    assert_eq!(player.assistant_profile.config, config);
    assert_eq!(player.assistant_profile.config_revision, 3);
}

#[test]
fn duplicate_clear_cannot_erase_rewards_received_after_first_clear() {
    // Arrange
    let (mut player, mut runtime) = fixture();
    let request = clear(&runtime);
    handle(&request, &mut player, &mut runtime).unwrap();
    runtime.statistics.kills = 9;
    let before = runtime.export_statistics();
    // Act
    let messages = handle(&request, &mut player, &mut runtime).unwrap();
    // Assert
    assert_eq!(result(&messages), AssistantControlResultKind::StaleRevision);
    assert_eq!(runtime.export_statistics(), before);
}

#[test]
fn old_run_cannot_clear_current_run() {
    // Arrange
    let (mut player, mut runtime) = fixture();
    let request = C2sMsg::AssistantStatisticsClear {
        client_request_id: 42,
        run_id: 6,
        expected_runtime_revision: runtime.revision,
        expected_statistics_sequence: 0,
    };
    let before = runtime.export_statistics();
    // Act
    let messages = handle(&request, &mut player, &mut runtime).unwrap();
    // Assert
    assert_eq!(result(&messages), AssistantControlResultKind::StaleRun);
    assert_eq!(runtime.export_statistics(), before);
}

#[test]
fn old_revision_cannot_refresh_current_run() {
    // Arrange
    let (mut player, mut runtime) = fixture();
    let request = C2sMsg::AssistantStatisticsRefresh {
        client_request_id: 42,
        run_id: runtime.run_id,
        expected_runtime_revision: 0,
    };
    // Act
    let messages = handle(&request, &mut player, &mut runtime).unwrap();
    // Assert
    assert_eq!(result(&messages), AssistantControlResultKind::StaleRevision);
    assert_eq!(runtime.presented_statistics().sequence, 0);
}

#[test]
fn source_file_import_replaces_authoritative_source_counters_without_stopping_actions() {
    // Arrange
    let (mut player, mut runtime) = fixture();
    let revision = runtime.revision;
    let request = C2sMsg::AssistantStatisticsImport {
        client_request_id: 42,
        run_id: runtime.run_id,
        expected_runtime_revision: revision,
        expected_statistics_sequence: runtime.presented_statistics().sequence,
        statistics: xlqy3_shared::models::AssistantStatistics {
            sequence: 999,
            running_ms: 12_000,
            kills: 7,
            experience: 800,
            numen: 9,
            pickup_attempts: 2,
            gather_attempts: 3,
            mining_attempts: 4,
            skinning_attempts: 5,
            named_items: vec![xlqy3_shared::models::AssistantNamedCount {
                name: "并蒂莲".into(),
                amount: 3,
            }],
            named_kills: vec![xlqy3_shared::models::AssistantNamedCount {
                name: "山贼".into(),
                amount: 7,
            }],
            named_uses: vec![xlqy3_shared::models::AssistantNamedCount {
                name: "试炼幻境卷轴".into(),
                amount: 2,
            }],
            ..Default::default()
        },
    };

    // Act
    let messages = handle(&request, &mut player, &mut runtime).unwrap();

    // Assert
    assert_eq!(result(&messages), AssistantControlResultKind::Accepted);
    let imported = runtime.export_statistics();
    assert_eq!(imported.sequence, 1);
    assert_eq!(imported.running_ms, 12_000);
    assert_eq!(imported.kills, 7);
    assert_eq!(imported.experience, 800);
    assert_eq!(imported.numen, 9);
    assert_eq!(imported.named_items[0].name, "并蒂莲");
    assert_eq!(imported.named_kills[0].amount, 7);
    assert_eq!(imported.named_uses[0].amount, 2);
    assert_eq!(runtime.revision, revision);
    assert_eq!(runtime.pending_navigation_id, Some(99));
    assert_eq!(runtime.pending_action_id, Some(98));
    assert_eq!(runtime.current_skill_id, "skill:55");
    assert_eq!(player.assistant_profile.statistics.counters, imported);
}

#[test]
fn malformed_source_file_statistics_fail_without_mutating_authority() {
    // Arrange
    let (mut player, mut runtime) = fixture();
    let before = runtime.export_statistics();
    let request = C2sMsg::AssistantStatisticsImport {
        client_request_id: 42,
        run_id: runtime.run_id,
        expected_runtime_revision: runtime.revision,
        expected_statistics_sequence: runtime.presented_statistics().sequence,
        statistics: xlqy3_shared::models::AssistantStatistics {
            named_items: vec![
                xlqy3_shared::models::AssistantNamedCount {
                    name: "并蒂莲".into(),
                    amount: 1,
                },
                xlqy3_shared::models::AssistantNamedCount {
                    name: "并蒂莲".into(),
                    amount: 2,
                },
            ],
            ..Default::default()
        },
    };

    // Act
    let messages = handle(&request, &mut player, &mut runtime).unwrap();

    // Assert
    assert_eq!(result(&messages), AssistantControlResultKind::InvalidConfig);
    assert_eq!(runtime.export_statistics(), before);
}

#[test]
fn clear_is_available_while_dead_and_stopped_without_reviving_or_starting() {
    // Arrange
    let mut player = PlayerState::default();
    player.pools.life = 0;
    player.actor.dead = true;
    let mut runtime = Runtime::default();
    runtime.statistics.kills = 2;
    let request = clear(&runtime);
    // Act
    let messages = handle(&request, &mut player, &mut runtime).unwrap();
    // Assert
    assert_eq!(result(&messages), AssistantControlResultKind::Accepted);
    assert_eq!(player.pools.life, 0);
    assert!(player.actor.dead);
    assert_eq!(runtime.phase, Phase::Idle);
    assert_eq!(runtime.run_id, 0);
    assert_eq!(runtime.statistics.kills, 0);
}

#[test]
fn exhausted_publication_sequence_fails_closed_without_erasing_counters() {
    // Arrange
    let (mut player, mut runtime) = fixture();
    let mut saved = runtime.export_statistics();
    saved.sequence = u64::MAX;
    runtime.restore_statistics(&saved);
    let request = clear(&runtime);
    // Act
    let messages = handle(&request, &mut player, &mut runtime).unwrap();
    // Assert
    assert_eq!(
        result(&messages),
        AssistantControlResultKind::CapabilityDenied
    );
    assert_eq!(runtime.export_statistics(), saved);
}

#[test]
fn unrelated_commands_are_left_to_the_normal_dispatcher() {
    // Arrange
    let (mut player, mut runtime) = fixture();
    // Act
    let messages = handle(&C2sMsg::Quit, &mut player, &mut runtime);
    // Assert
    assert!(messages.is_none());
}

#[test]
fn drained_receipts_become_item_lines_in_first_receipt_order_without_an_assistant() {
    // Arrange: an idle player; one grant on the owner, one on the world copy.
    let mut player = PlayerState {
        name: "收物提示".into(),
        ..Default::default()
    };
    let mut world = World::new(
        Default::default(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    );
    let mut online = player.clone();
    crate::inventory::record_source_item_receipt(&mut online.inventory, "铁矿石", 1);
    crate::inventory::record_source_item_receipt(&mut player.inventory, "金创药", 3);
    world.online.insert(player.name.clone(), online);

    // Act
    let drained = drain_receipts(&mut player, &mut world);

    // Assert
    let texts: Vec<_> = drained
        .item_lines
        .iter()
        .map(|line| match line {
            S2cMsg::ItemReceived { text } => text.as_str(),
            other => panic!("not an item line: {other:?}"),
        })
        .collect();
    assert_eq!(
        texts,
        ["你得到了铁矿石，数量：1", "你得到了金创药，数量：3"]
    );
    assert!(!drained.statistics_changed);
    assert!(drain_receipts(&mut player, &mut world)
        .item_lines
        .is_empty());
}

#[test]
fn a_receipt_on_both_copies_or_a_delayed_copy_prints_one_item_line() {
    // Arrange: the owner and its world copy share one committed receipt.
    let mut player = PlayerState {
        name: "收物去重".into(),
        ..Default::default()
    };
    let mut world = World::new(
        Default::default(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    );
    crate::inventory::record_source_item_receipt(&mut player.inventory, "莲花", 1);
    let delayed = player.clone();
    world.online.insert(player.name.clone(), player.clone());

    // Act
    let first = drain_receipts(&mut player, &mut world).item_lines.len();
    world.online.insert(player.name.clone(), delayed);
    let second = drain_receipts(&mut player, &mut world).item_lines.len();

    // Assert
    assert_eq!((first, second), (1, 0));
}
