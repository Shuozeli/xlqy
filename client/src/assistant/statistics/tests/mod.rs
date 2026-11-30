use crate::assistant::AssistantServerStatus;
use xlqy_core::assistant::statistics::Snapshot;

fn ready() -> AssistantServerStatus {
    let mut status = AssistantServerStatus::default();
    status.apply_runtime(7, 10, 1, 1, true, 0, "target".into(), "skill".into());
    assert!(status.apply_statistics(
        7,
        Snapshot {
            sequence: 5,
            kills: 6,
            ..Default::default()
        }
    ));
    status
}

#[test]
fn old_run_and_uninitialized_snapshots_cannot_populate_statistics() {
    // Arrange
    let mut empty = AssistantServerStatus::default();
    let mut status = ready();
    let before = status.clone();
    // Act
    let unknown = empty.apply_statistics(0, Snapshot::default());
    let old = status.apply_statistics(
        6,
        Snapshot {
            sequence: 99,
            ..Default::default()
        },
    );
    // Assert
    assert!(!unknown && !old);
    assert_eq!(status, before);
    assert!(!empty.statistics_ready);
}

#[test]
fn newer_stats_can_update_without_rolling_back_runtime_and_cached_duplicate_is_inert() {
    // Arrange
    let mut status = ready();
    assert!(!status.apply_runtime(7, 9, 1, 2, true, 0, "stale".into(), "stale".into()));
    // Act
    let applied = status.apply_statistics(
        7,
        Snapshot {
            sequence: 6,
            kills: 7,
            ..Default::default()
        },
    );
    let duplicate = status.apply_statistics(
        7,
        Snapshot {
            sequence: 6,
            kills: 999,
            ..Default::default()
        },
    );
    // Assert
    assert!(applied && !duplicate);
    assert_eq!(status.statistics.kills, 7);
    assert_eq!(status.runtime_revision, 10);
    assert_eq!(status.target_entity_id, "target");
}

#[test]
fn accepted_clear_waits_for_authoritative_new_sequence_and_rejection_keeps_values() {
    // Arrange
    let mut status = ready();
    status.statistics_pending = Some(42);
    // Act
    status.apply_control_receipt(42, 0, String::new());
    // Assert
    assert_eq!(status.statistics_pending, Some(42));
    assert_eq!(status.statistics.kills, 6);
    assert!(!status.statistics_view().controls_enabled);
    // Act: source clear response, not optimistic mutation.
    assert!(status.apply_statistics(
        7,
        Snapshot {
            sequence: 6,
            ..Default::default()
        }
    ));
    assert_eq!(status.statistics.kills, 0);
    assert!(status.statistics_view().controls_enabled);
    status.statistics_pending = Some(43);
    status.apply_control_receipt(42, 3, "old receipt".into());
    assert_eq!(status.statistics_pending, Some(43));
    status.apply_control_receipt(43, 3, "stale-statistics".into());
    assert_eq!(status.statistics_pending, None);
    assert_eq!(status.statistics_feedback, "stale-statistics");
    assert_eq!(status.statistics.sequence, 6);
}

#[test]
fn observation_serialization_keeps_named_count_schema_and_session_reset_drops_old_baseline() {
    // Arrange
    let mut status = ready();
    status
        .statistics
        .0
        .named_items
        .push(xlqy_core::assistant::statistics::NamedCount {
            name: "铁矿".into(),
            amount: 2,
        });
    // Act
    let observation = serde_json::to_value(&status.statistics).unwrap();
    crate::assistant_window::clear_session(&mut status);
    // Assert
    assert_eq!(observation["named_items"][0]["name"], "铁矿");
    assert_eq!(observation["named_items"][0]["amount"], 2);
    assert!(!status.statistics_ready);
    assert_eq!(status.statistics.sequence, 0);
}

#[test]
fn recording_transport_receives_one_typed_command_and_blocks_pending_duplicate() {
    // Arrange
    let mut status = ready();
    let mut frames = Vec::new();
    // Act
    for id in [42, 43] {
        super::adapter::send_request(
            &mut status,
            id,
            xlqy_core::assistant::statistics::Action::Clear,
            |bytes| {
                frames.push(bytes.to_vec());
                Ok(())
            },
        );
    }
    // Assert
    assert_eq!(frames.len(), 1);
    assert_eq!(
        xlqy_wire::c2s_message_kind(&frames[0]).unwrap(),
        xlqy_wire::proto::wrapper::xlqy3::proto::AnyC2s::C2sAssistantStatisticsClear.0
    );
    assert_eq!(status.statistics_pending, Some(42));
    assert_eq!(status.statistics.kills, 6);
}

#[test]
fn source_file_import_sends_one_typed_authoritative_statistics_command() {
    // Arrange
    let mut status = ready();
    let mut frames = Vec::new();
    let imported = Snapshot {
        running_ms: 12_000,
        kills: 7,
        named_items: vec![xlqy_core::assistant::statistics::NamedCount {
            name: "并蒂莲".into(),
            amount: 3,
        }],
        ..Default::default()
    };

    // Act
    let result = super::adapter::send_import(&mut status, 44, imported, |bytes| {
        frames.push(bytes.to_vec());
        Ok(())
    });

    // Assert
    assert_eq!(result, Ok(()));
    assert_eq!(frames.len(), 1);
    assert_eq!(
        xlqy_wire::c2s_message_kind(&frames[0]).unwrap(),
        xlqy_wire::proto::wrapper::xlqy3::proto::AnyC2s::C2sAssistantStatisticsImport.0
    );
    assert_eq!(status.statistics_pending, Some(44));
    assert_eq!(status.statistics_feedback, "正在导入设置文件中的助手统计");
    assert_eq!(status.statistics.kills, 6);
}

#[test]
fn source_file_import_fails_closed_while_another_statistics_request_is_pending() {
    // Arrange
    let mut status = ready();
    status.statistics_pending = Some(43);
    let mut sent = false;

    // Act
    let result = super::adapter::send_import(&mut status, 44, Snapshot::default(), |_| {
        sent = true;
        Ok(())
    });

    // Assert
    assert_eq!(result, Err("助手统计尚未同步或正在处理其他请求"));
    assert!(!sent);
    assert_eq!(status.statistics_pending, Some(43));
}

#[test]
fn failed_transport_preserves_display_and_reenables_controls_with_feedback() {
    // Arrange
    let mut status = ready();
    let before = status.statistics.clone();
    // Act
    super::adapter::send_request(
        &mut status,
        42,
        xlqy_core::assistant::statistics::Action::Refresh,
        |_| Err("offline"),
    );
    // Assert
    assert_eq!(status.statistics, before);
    assert_eq!(status.statistics_pending, None);
    assert_eq!(status.statistics_feedback, "连接已断开");
    assert!(status.statistics_view().controls_enabled);
}

#[test]
fn periodic_publication_before_receipt_cannot_complete_pending_clear_or_hide_rejection() {
    // Arrange
    let mut status = ready();
    status.statistics_pending = Some(42);
    // Act
    status.apply_statistics(
        7,
        Snapshot {
            sequence: 6,
            kills: 7,
            ..Default::default()
        },
    );
    // Assert
    assert_eq!(status.statistics_pending, Some(42));
    assert!(!status.statistics_view().controls_enabled);
    // Act
    status.statistics_receipt(42, 3, "stale-statistics");
    // Assert
    assert_eq!(status.statistics_pending, None);
    assert_eq!(status.statistics_feedback, "stale-statistics");
    assert_eq!(status.statistics.kills, 7);
}
