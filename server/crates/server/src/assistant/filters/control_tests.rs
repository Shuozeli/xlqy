use crate::assistant::{handle_control_command, Runtime};
use xlqy3_shared::models::*;

fn configuration(enabled: bool) -> StoredAssistantConfig {
    StoredAssistantConfig {
        activities: vec![StoredAssistantActivityConfig {
            kind: StoredAssistantActivityKind::Gather,
            enabled: true,
            filter: StoredAssistantTargetFilter {
                name_filter_enabled: Some(enabled),
                include_exact_names: vec!["药草".into(), "".into(), "药草".into()],
                ..Default::default()
            },
        }],
        ..Default::default()
    }
}

fn save(config: StoredAssistantConfig, version: u32, revision: u64) -> C2sMsg {
    C2sMsg::AssistantUpdateConfig {
        client_request_id: 9,
        run_id: 0,
        expected_runtime_revision: 0,
        expected_config_revision: revision,
        config_version: version,
        config,
    }
}

#[test]
fn save_off_and_on_acknowledge_exact_memo_with_authoritative_revision() {
    for enabled in [false, true] {
        // Arrange
        let config = configuration(enabled);
        let mut profile = AssistantProfile {
            config_revision: 31,
            ..Default::default()
        };
        let mut runtime = Runtime::default();
        let mut next_run = 0;
        // Act
        let result = handle_control_command(
            &save(config.clone(), ASSISTANT_CONFIG_SCHEMA_VERSION, 31),
            &mut profile,
            &mut runtime,
            &mut next_run,
            100,
        )
        .unwrap();
        // Assert
        assert_eq!(profile.config, config);
        assert_eq!(profile.config_revision, 32);
        assert!(
            matches!(result.as_slice(), [S2cMsg::AssistantControlResult {kind: AssistantControlResultKind::Accepted, ..}, S2cMsg::AssistantConfigChanged { config_version, config_revision: 32, validated_config, .. }] if *config_version == ASSISTANT_CONFIG_SCHEMA_VERSION && validated_config == &config)
        );
    }
}

#[test]
fn stale_legacy_and_invalid_saves_cannot_overwrite_the_profile() {
    for boundary in ["stale", "v6", "malformed", "legacy-advanced"] {
        // Arrange
        let mut config = configuration(false);
        let mut version = ASSISTANT_CONFIG_SCHEMA_VERSION;
        let mut revision = 31;
        match boundary {
            "stale" => revision = 30,
            "v6" => version = 6,
            "malformed" => config.activities[0]
                .filter
                .include_exact_names
                .push("\0".into()),
            _ => {
                config.activities[0].filter.name_filter_enabled = None;
                config.activities[0].filter.boss_policy = StoredAssistantBossPolicy::OnlyBosses;
            }
        }
        let mut profile = AssistantProfile {
            config_revision: 31,
            ..Default::default()
        };
        let before = profile.clone();
        // Act
        let result = handle_control_command(
            &save(config, version, revision),
            &mut profile,
            &mut Runtime::default(),
            &mut 0,
            100,
        )
        .unwrap();
        // Assert
        assert_eq!(profile, before);
        let expected = match boundary {
            "stale" => "stale-revision",
            "v6" => "unsupported-config-version",
            "malformed" => "invalid-source-name-filter",
            _ => "legacy-target-filter-requires-review",
        };
        assert!(
            matches!(
                result.first(),
                Some(S2cMsg::AssistantControlResult { kind, reason, .. })
                    if *kind != AssistantControlResultKind::Accepted && reason == expected
            ),
            "unexpected result for {boundary}: {result:?}"
        );
        if boundary == "stale" {
            assert!(matches!(result.get(1), Some(S2cMsg::AssistantSnapshot { .. })));
        } else {
            assert_eq!(result.len(), 1);
        }
    }
}
