use xlqy3_shared::{
    encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c},
    models::*,
};

fn counters() -> AssistantStatistics {
    AssistantStatistics {
        sequence: 9,
        running_ms: 3_661_000,
        experience: -150,
        numen: -3,
        kills: 2,
        pickup_attempts: 3,
        gather_attempts: 4,
        mining_attempts: 5,
        skinning_attempts: 6,
        named_items: vec![
            AssistantNamedCount {
                name: "铜矿石".into(),
                amount: 2,
            },
            AssistantNamedCount {
                name: "药草".into(),
                amount: 1,
            },
        ],
        named_kills: vec![AssistantNamedCount {
            name: "凌波仙子".into(),
            amount: 2,
        }],
        named_uses: vec![AssistantNamedCount {
            name: "金疮药".into(),
            amount: 7,
        }],
        ..Default::default()
    }
}

#[test]
fn durable_identity_tables_reject_duplicates_and_empty_ids_without_collapsing_rows() {
    for table in 0..3 {
        for invalid in ["", "item:lotus"] {
            // Arrange
            let mut record = StoredAssistantStatistics::default();
            let rows = match table {
                0 => &mut record.counters.currencies,
                1 => &mut record.counters.items_gained,
                _ => &mut record.counters.items_consumed,
            };
            rows.extend([
                AssistantAmount {
                    stable_id: "item:lotus".into(),
                    amount: -3,
                },
                AssistantAmount {
                    stable_id: invalid.into(),
                    amount: 2,
                },
            ]);
            // Act
            let result = record.validate();
            // Assert
            assert!(result.is_err());
        }
    }
}

#[test]
fn snapshot_preserves_signed_totals_attempt_counts_and_ordered_name_tables() {
    // Arrange
    let expected = counters();
    let message = S2cMsg::AssistantSnapshot {
        run_checkbox_checked: false,
        run_id: 7,
        runtime_revision: 3,
        config_revision: 1,
        phase: AssistantRuntimePhase::Searching,
        reason: AssistantRuntimeStopReason::None,
        target_entity_id: String::new(),
        current_skill_id: String::new(),
        started_at_server_ms: 10,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        validated_config: StoredAssistantConfig::default(),
        statistics: expected.clone(),
    };
    // Act
    let restored = decode_s2c(&encode_s2c(&message)).unwrap();
    // Assert
    assert!(
        matches!(restored, S2cMsg::AssistantSnapshot {statistics,..} if statistics == expected)
    );
}

#[test]
fn refresh_preserves_control_identity() {
    // Arrange
    let request = C2sMsg::AssistantStatisticsRefresh {
        client_request_id: 29,
        run_id: 30,
        expected_runtime_revision: 31,
    };
    // Act
    let decoded = decode_c2s(&encode_c2s(&request)).unwrap();
    // Assert
    assert!(matches!(
        decoded,
        C2sMsg::AssistantStatisticsRefresh {
            client_request_id: 29,
            run_id: 30,
            expected_runtime_revision: 31
        }
    ));
}

#[test]
fn clear_preserves_the_published_statistics_generation() {
    // Arrange
    let request = C2sMsg::AssistantStatisticsClear {
        client_request_id: 29,
        run_id: 30,
        expected_runtime_revision: 31,
        expected_statistics_sequence: 999,
    };
    // Act
    let decoded = decode_c2s(&encode_c2s(&request)).unwrap();
    // Assert
    assert!(matches!(
        decoded,
        C2sMsg::AssistantStatisticsClear {
            client_request_id: 29,
            run_id: 30,
            expected_runtime_revision: 31,
            expected_statistics_sequence: 999
        }
    ));
}

#[test]
fn source_file_import_preserves_statistics_and_all_concurrency_tokens() {
    // Arrange
    let expected = counters();
    let request = C2sMsg::AssistantStatisticsImport {
        client_request_id: 29,
        run_id: 30,
        expected_runtime_revision: 31,
        expected_statistics_sequence: 32,
        statistics: expected.clone(),
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&request)).unwrap();

    // Assert
    assert!(matches!(
        decoded,
        C2sMsg::AssistantStatisticsImport {
            client_request_id: 29,
            run_id: 30,
            expected_runtime_revision: 31,
            expected_statistics_sequence: 32,
            statistics,
        } if statistics == expected
    ));
}

#[test]
fn durable_statistics_round_trip_keeps_live_counters_without_runtime_ownership() {
    // Arrange
    let expected = StoredAssistantStatistics {
        counters: counters(),
        ..Default::default()
    };
    let bytes = serde_json::to_vec(&expected).unwrap();
    // Act
    let restored: StoredAssistantStatistics = serde_json::from_slice(&bytes).unwrap();
    // Assert
    assert_eq!(restored, expected);
    assert!(restored.validate().is_ok());
    let value = serde_json::to_value(&restored).unwrap();
    assert!(value.get("run_id").is_none());
    assert!(value.get("exp_baseline").is_none());
}

#[test]
fn legacy_profile_without_statistics_starts_with_explicit_versioned_zero_counters() {
    // Arrange
    let mut legacy = serde_json::to_value(AssistantProfile::default()).unwrap();
    legacy.as_object_mut().unwrap().remove("statistics");
    // Act
    let migrated: AssistantProfile = serde_json::from_value(legacy).unwrap();
    // Assert
    assert_eq!(migrated.statistics, StoredAssistantStatistics::default());
}

#[test]
fn explicit_malformed_records_are_not_treated_as_legacy_missing_data() {
    for record in [
        serde_json::Value::Null,
        serde_json::json!({"schema_version":1}),
        serde_json::json!({"schema_version":1,"counters":{}}),
    ] {
        // Arrange
        let mut value = serde_json::to_value(AssistantProfile::default()).unwrap();
        value["statistics"] = record;
        // Act
        let restored = serde_json::from_value::<AssistantProfile>(value);
        // Assert
        assert!(restored.is_err());
    }
}

#[test]
fn invalid_versions_duplicates_empty_names_and_fractional_callbacks_fail_closed() {
    let good = StoredAssistantStatistics {
        counters: counters(),
        ..Default::default()
    };
    let mut cases = vec![good.clone(); 5];
    cases[0].schema_version = 999;
    cases[1]
        .counters
        .named_items
        .push(good.counters.named_items[0].clone());
    cases[2].counters.named_kills[0].name.clear();
    cases[3].counters.named_uses[0].amount = 0;
    cases[4].counters.running_ms += 1;
    for record in cases {
        // Arrange above / Act
        let result = record.validate();
        // Assert
        assert!(result.is_err());
    }
}
