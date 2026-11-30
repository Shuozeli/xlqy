use crate::{proto::wrapper::xlqy3::proto as p, S2cKind};
use xlqy_app::{assistant_statistics::Command, ClientCommand};
use xlqy_core::assistant::statistics::{NamedCount, Snapshot};

#[test]
fn refresh_and_clear_public_encoder_preserve_each_concurrency_token() {
    // Arrange
    let refresh = ClientCommand::AssistantStatistics(Command::Refresh {
        client_request_id: 41,
        run_id: 7,
        expected_runtime_revision: 8,
    });
    let clear = ClientCommand::AssistantStatistics(Command::Clear {
        client_request_id: 42,
        run_id: 7,
        expected_runtime_revision: 8,
        expected_statistics_sequence: 9,
    });
    // Act
    let refresh_bytes = crate::encode_client_command(&refresh);
    let clear_bytes = crate::encode_client_command(&clear);
    let refresh_root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&refresh_bytes).unwrap();
    let clear_root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&clear_bytes).unwrap();
    // Assert
    let refresh = refresh_root
        .msg_as_c2s_assistant_statistics_refresh()
        .unwrap();
    assert_eq!(
        (
            refresh.client_request_id(),
            refresh.run_id(),
            refresh.expected_runtime_revision()
        ),
        (41, 7, 8)
    );
    let clear = clear_root.msg_as_c2s_assistant_statistics_clear().unwrap();
    assert_eq!(
        (
            clear.client_request_id(),
            clear.run_id(),
            clear.expected_runtime_revision(),
            clear.expected_statistics_sequence()
        ),
        (42, 7, 8, 9)
    );
}

#[test]
fn source_file_import_encodes_all_source_counters_and_concurrency_tokens() {
    // Arrange
    let command = ClientCommand::AssistantStatistics(Command::Import {
        client_request_id: 71,
        run_id: 72,
        expected_runtime_revision: 73,
        expected_statistics_sequence: 74,
        statistics: Snapshot {
            running_ms: 12_000,
            kills: 7,
            named_items: vec![NamedCount {
                name: "并蒂莲".into(),
                amount: 3,
            }],
            ..Default::default()
        },
    });

    // Act
    let bytes = crate::encode_client_command(&command);
    let root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let imported = root.msg_as_c2s_assistant_statistics_import().unwrap();
    let statistics = imported.statistics().unwrap();

    // Assert
    assert_eq!(root.msg_type(), p::AnyC2s::C2sAssistantStatisticsImport);
    assert_eq!(imported.client_request_id(), 71);
    assert_eq!(imported.run_id(), 72);
    assert_eq!(imported.expected_runtime_revision(), 73);
    assert_eq!(imported.expected_statistics_sequence(), 74);
    assert_eq!(statistics.running_ms(), 12_000);
    assert_eq!(statistics.kills(), 7);
    let row = statistics.named_items().unwrap().get(0);
    assert_eq!(row.name(), Some("并蒂莲"));
    assert_eq!(row.amount(), 3);
}

#[test]
fn full_snapshot_decoder_keeps_original_names_order_signed_totals_and_attempts() {
    // Arrange
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let mut rows = Vec::new();
    for (name, amount) in [("铁矿", 2), ("药草", 8)] {
        let name = b.create_string(name);
        rows.push(p::AssistantNamedCount::create(
            &mut b,
            &p::AssistantNamedCountArgs {
                name: Some(name),
                amount,
            },
        ));
    }
    let rows = b.create_vector(&rows);
    let stats = p::AssistantStatisticsSnapshot::create(
        &mut b,
        &p::AssistantStatisticsSnapshotArgs {
            sequence: 9,
            running_ms: 60000,
            combat_ms: 2000,
            kills: 3,
            deaths: 4,
            experience: -5,
            numen: -6,
            pickup_attempts: 1,
            gather_attempts: 7,
            mining_attempts: 8,
            skinning_attempts: 9,
            named_items: Some(rows),
            named_kills: Some(rows),
            named_uses: Some(rows),
            ..Default::default()
        },
    );
    let state = p::S2cAssistantSnapshot::create(
        &mut b,
        &p::S2cAssistantSnapshotArgs {
            statistics: Some(stats),
            ..Default::default()
        },
    );
    let root = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAssistantSnapshot,
            msg: Some(state.as_union_value()),
        },
    );
    b.finish_size_prefixed(root, None);
    // Act
    let decoded = crate::decode_s2c(b.finished_data());
    // Assert
    let S2cKind::AssistantSnapshot(state) = decoded else {
        panic!("typed statistics snapshot")
    };
    let stats = state.statistics.unwrap();
    assert_eq!(
        (
            stats.sequence,
            stats.running_ms,
            stats.combat_ms,
            stats.kills,
            stats.deaths
        ),
        (9, 60000, 2000, 3, 4)
    );
    assert_eq!((stats.experience, stats.numen), (-5, -6));
    assert_eq!(
        (
            stats.pickup_attempts,
            stats.gather_attempts,
            stats.mining_attempts,
            stats.skinning_attempts
        ),
        (1, 7, 8, 9)
    );
    for list in [&stats.named_items, &stats.named_kills, &stats.named_uses] {
        assert_eq!(
            list.iter()
                .map(|row| (row.name.as_str(), row.amount))
                .collect::<Vec<_>>(),
            vec![("铁矿", 2), ("药草", 8)]
        );
    }
}

#[test]
fn absent_new_fields_decode_to_empty_and_malformed_bytes_never_create_statistics() {
    // Arrange
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let root = p::AssistantStatisticsSnapshot::create(&mut b, &Default::default());
    b.finish(root, None);
    // Act
    let stats = super::decode(
        flatbuffers::root::<p::AssistantStatisticsSnapshot>(b.finished_data()).unwrap(),
    );
    let malformed = crate::decode_s2c(&[1, 2, 3]);
    // Assert
    assert_eq!(stats, Default::default());
    assert!(!matches!(malformed, S2cKind::AssistantSnapshot(_)));
}
