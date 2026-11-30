use xlqy3_shared::{
    assistant_meditation::{Config, Rule},
    encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c},
    models::*,
    proto::wrapper::xlqy3::proto as p,
};

fn config() -> StoredAssistantConfig {
    let rule = |enabled, threshold_percent| Rule {
        enabled,
        threshold_percent,
    };
    StoredAssistantConfig {
        meditation: Config {
            enabled: true,
            life: rule(true, i32::MIN),
            thew: rule(false, 137),
            mana: rule(true, -5),
            pet_life: rule(false, i32::MAX),
        },
        ..Default::default()
    }
}

#[test]
fn meditation_update_roundtrips_and_has_independent_named_wire_fields() {
    // Arrange
    let expected = config();
    let message = C2sMsg::AssistantUpdateConfig {
        client_request_id: 9,
        run_id: 0,
        expected_runtime_revision: 0,
        expected_config_revision: 17,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        config: expected.clone(),
    };
    // Act
    let bytes = encode_c2s(&message);
    let decoded = decode_c2s(&bytes).unwrap();
    // Assert
    assert!(matches!(decoded, C2sMsg::AssistantUpdateConfig {
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION, config, ..
    } if config == expected));
    let root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let actual = root
        .msg_as_c2s_assistant_update_config()
        .unwrap()
        .config()
        .unwrap()
        .meditation()
        .unwrap();
    assert!(actual.enabled());
    for (actual, expected) in [
        (actual.life().unwrap(), &expected.meditation.life),
        (actual.thew().unwrap(), &expected.meditation.thew),
        (actual.mana().unwrap(), &expected.meditation.mana),
        (actual.pet_life().unwrap(), &expected.meditation.pet_life),
    ] {
        assert_eq!(actual.enabled(), expected.enabled);
        assert_eq!(actual.threshold_percent(), expected.threshold_percent);
    }
}

#[test]
fn meditation_broadcast_and_durable_profile_preserve_disabled_edits() {
    // Arrange
    let mut expected = config();
    expected.meditation.enabled = false;
    let profile = AssistantProfile {
        config: expected.clone(),
        ..Default::default()
    };
    let message = S2cMsg::AssistantConfigChanged {
        config_revision: 17,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        validated_config: expected.clone(),
        changed_at_server_ms: 456,
    };
    // Act
    let decoded = decode_s2c(&encode_s2c(&message)).unwrap();
    let restored: AssistantProfile =
        serde_json::from_slice(&serde_json::to_vec(&profile).unwrap()).unwrap();
    // Assert
    assert!(
        matches!(decoded, S2cMsg::AssistantConfigChanged { validated_config, .. } if validated_config == expected)
    );
    assert_eq!(restored, profile);
}

#[test]
fn generated_input_decodes_four_distinct_rows_and_omitted_rows_default_off() {
    for omit in [false, true] {
        // Arrange: generated builder, independent from the owned encoder.
        let mut b = flatbuffers::FlatBufferBuilder::new();
        let mut row = |percent| {
            p::AssistantMeditationRule::create(
                &mut b,
                &p::AssistantMeditationRuleArgs {
                    enabled: percent != 22,
                    threshold_percent: percent,
                },
            )
        };
        let (life, thew, mana, pet_life) = (row(21), row(22), row(23), row(24));
        let meditation = p::AssistantMeditationConfig::create(
            &mut b,
            &p::AssistantMeditationConfigArgs {
                enabled: true,
                life: Some(life),
                thew: Some(thew),
                mana: (!omit).then_some(mana),
                pet_life: (!omit).then_some(pet_life),
            },
        );
        let config = p::AssistantConfig::create(
            &mut b,
            &p::AssistantConfigArgs {
                meditation: Some(meditation),
                ..Default::default()
            },
        );
        let update = p::C2sAssistantUpdateConfig::create(
            &mut b,
            &p::C2sAssistantUpdateConfigArgs {
                config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
                config: Some(config),
                ..Default::default()
            },
        );
        let root = p::C2sWrapper::create(
            &mut b,
            &p::C2sWrapperArgs {
                msg_type: p::AnyC2s::C2sAssistantUpdateConfig,
                msg: Some(update.as_union_value()),
            },
        );
        b.finish_size_prefixed(root, None);
        // Act
        let decoded = decode_c2s(b.finished_data()).unwrap();
        // Assert
        let C2sMsg::AssistantUpdateConfig { config, .. } = decoded else {
            panic!("update")
        };
        let actual = config.meditation;
        assert!(actual.enabled);
        assert_eq!(
            actual.life,
            Rule {
                enabled: true,
                threshold_percent: 21
            }
        );
        assert_eq!(
            actual.thew,
            Rule {
                enabled: false,
                threshold_percent: 22
            }
        );
        assert_eq!(
            actual.mana,
            if omit {
                Rule::default()
            } else {
                Rule {
                    enabled: true,
                    threshold_percent: 23,
                }
            }
        );
        assert_eq!(
            actual.pet_life,
            if omit {
                Rule::default()
            } else {
                Rule {
                    enabled: true,
                    threshold_percent: 24,
                }
            }
        );
        assert_eq!(config.medicine, Default::default());
    }
}
