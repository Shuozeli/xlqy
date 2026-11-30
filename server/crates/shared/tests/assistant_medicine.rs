use xlqy3_shared::{
    assistant_medicine::{Config, Rule},
    encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c},
    models::*,
    proto::wrapper::xlqy3::proto as p,
};

fn medicine() -> Config {
    let rule = |enabled, percent, seconds, name: &str| Rule {
        enabled,
        threshold_percent: percent,
        interval_seconds: seconds,
        item_name: name.into(),
    };
    Config {
        enabled: true,
        life: rule(true, 41, 2, "小还丹"),
        thew: rule(false, 52, 0, " 体力药 "),
        mana: rule(true, 63, -7, "法力药"),
        pet_life: rule(true, 74, 11, "宠物食品"),
    }
}

#[test]
fn assistant_medicine_update_roundtrips_every_named_rule_without_reordering_or_clamping() {
    // Arrange
    let expected = StoredAssistantConfig {
        medicine: medicine(),
        ..Default::default()
    };
    let message = C2sMsg::AssistantUpdateConfig {
        client_request_id: 9,
        run_id: 2,
        expected_runtime_revision: 3,
        expected_config_revision: 7,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        config: expected.clone(),
    };
    // Act
    let result = decode_c2s(&encode_c2s(&message)).unwrap();
    // Assert
    assert!(matches!(result, C2sMsg::AssistantUpdateConfig {
        client_request_id: 9, run_id: 2, expected_runtime_revision: 3,
        expected_config_revision: 7, config_version: ASSISTANT_CONFIG_SCHEMA_VERSION, config,
    } if config == expected));
}

#[test]
fn assistant_medicine_broadcast_preserves_disabled_edits_and_signed_values() {
    // Arrange
    let mut expected = StoredAssistantConfig {
        medicine: medicine(),
        ..Default::default()
    };
    expected.medicine.enabled = false;
    expected.medicine.life.threshold_percent = i32::MIN;
    expected.medicine.life.interval_seconds = i32::MAX;
    let message = S2cMsg::AssistantConfigChanged {
        config_revision: 17,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        validated_config: expected.clone(),
        changed_at_server_ms: 456,
    };
    // Act
    let bytes = encode_s2c(&message);
    let result = decode_s2c(&bytes).unwrap();
    // Assert
    assert!(matches!(result, S2cMsg::AssistantConfigChanged {
        config_revision: 17, config_version: ASSISTANT_CONFIG_SCHEMA_VERSION, validated_config, changed_at_server_ms: 456,
    } if validated_config == expected));
    // Independent schema access prevents symmetric encode/decode swaps from
    // making an incorrect life/thew/mana/pet mapping pass a round-trip test.
    let root = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes).unwrap();
    let actual = root
        .msg_as_s2c_assistant_config_changed()
        .unwrap()
        .validated_config()
        .unwrap()
        .medicine()
        .unwrap();
    assert!(!actual.enabled());
    for (rule, expected) in [
        (actual.life().unwrap(), &expected.medicine.life),
        (actual.thew().unwrap(), &expected.medicine.thew),
        (actual.mana().unwrap(), &expected.medicine.mana),
        (actual.pet_life().unwrap(), &expected.medicine.pet_life),
    ] {
        assert_eq!(rule.enabled(), expected.enabled);
        assert_eq!(rule.threshold_percent(), expected.threshold_percent);
        assert_eq!(rule.interval_seconds(), expected.interval_seconds);
        assert_eq!(rule.item_name(), Some(expected.item_name.as_str()));
    }
}

#[test]
fn assistant_medicine_omitted_wire_field_has_explicit_disabled_defaults() {
    // Arrange: independent generated builder, not the owned encoder.
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let config = p::AssistantConfig::create(&mut builder, &Default::default());
    let update = p::C2sAssistantUpdateConfig::create(
        &mut builder,
        &p::C2sAssistantUpdateConfigArgs {
            config_version: 4,
            config: Some(config),
            ..Default::default()
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut builder,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sAssistantUpdateConfig,
            msg: Some(update.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    // Act
    let result = decode_c2s(builder.finished_data()).unwrap();
    // Assert
    let C2sMsg::AssistantUpdateConfig { config, .. } = result else {
        panic!("update")
    };
    assert_eq!(config.medicine, Config::default());
    assert!(!config.medicine.enabled);
    assert_eq!(config.medicine.life.threshold_percent, 50);
    assert_eq!(config.medicine.life.interval_seconds, 2);
}

#[test]
fn assistant_medicine_durable_storage_roundtrips_and_rejects_malformed_rules() {
    // Arrange
    let expected = AssistantProfile {
        config: StoredAssistantConfig {
            medicine: medicine(),
            ..Default::default()
        },
        ..Default::default()
    };
    let encoded = serde_json::to_vec(&expected).unwrap();
    // Act
    let decoded: AssistantProfile = serde_json::from_slice(&encoded).unwrap();
    // Assert
    assert_eq!(decoded, expected);
    for malformed in [
        r#"{"enabled":true,"life":{"enabled":true,"threshold_percent":"50","interval_seconds":2,"item_name":"药"}}"#,
        r#"{"enabled":true,"unknown_rule":{}}"#,
        r#"{"enabled":true,"life":{"enabled":true,"threshold_percent":50,"interval_seconds":2147483648,"item_name":"药"}}"#,
    ] {
        assert!(serde_json::from_str::<Config>(malformed).is_err());
    }
}
