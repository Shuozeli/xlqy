use xlqy_core::assistant::{escape::Config, CONFIG_SCHEMA_VERSION};
use xlqy_wire::{proto::wrapper::xlqy3::proto as p, *};

#[test]
fn outgoing_update_envelope_keeps_each_escape_checkbox() {
    for bits in 0u8..32 {
        // Arrange
        let config = AssistantConfigState {
            escape: Config {
                enabled: bits & 1 != 0,
                green: bits & 2 != 0,
                blue: bits & 4 != 0,
                purple: bits & 8 != 0,
                gold: bits & 16 != 0,
            },
            ..Default::default()
        };
        // Act
        let bytes = encode_assistant_config(17, 2, 3, 4, CONFIG_SCHEMA_VERSION, &config);
        // Assert
        let root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
        let actual = root
            .msg_as_c2s_assistant_update_config()
            .unwrap()
            .config()
            .unwrap()
            .escape()
            .unwrap();
        assert_eq!(actual.enabled(), bits & 1 != 0);
        assert_eq!(actual.green(), bits & 2 != 0);
        assert_eq!(actual.blue(), bits & 4 != 0);
        assert_eq!(actual.purple(), bits & 8 != 0);
        assert_eq!(actual.gold(), bits & 16 != 0);
    }
}

#[test]
fn outgoing_auto_mount_is_not_encoded_as_a_protection_master_checkbox() {
    // Arrange
    let config = AssistantConfigState {
        auto_mount: true,
        ..Default::default()
    };
    // Act
    let bytes = encode_assistant_config(1, 2, 3, 4, CONFIG_SCHEMA_VERSION, &config);
    // Assert
    let root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let actual = root
        .msg_as_c2s_assistant_update_config()
        .unwrap()
        .config()
        .unwrap();
    assert!(actual.auto_mount());
    assert!(!actual.escape().unwrap().enabled());
    assert!(!actual.meditation().unwrap().enabled());
}

#[test]
fn incoming_broadcast_keeps_each_escape_checkbox_and_only_defaults_absent_table() {
    for bits in 0u8..=32 {
        // Arrange: independent generated wire input, 32 omits the table.
        let mut b = flatbuffers::FlatBufferBuilder::new();
        let escape = p::AssistantEscapeConfig::create(
            &mut b,
            &p::AssistantEscapeConfigArgs {
                enabled: bits & 1 != 0,
                green: bits & 2 != 0,
                blue: bits & 4 != 0,
                purple: bits & 8 != 0,
                gold: bits & 16 != 0,
            },
        );
        let config = p::AssistantConfig::create(
            &mut b,
            &p::AssistantConfigArgs {
                escape: (bits < 32).then_some(escape),
                ..Default::default()
            },
        );
        let changed = p::S2cAssistantConfigChanged::create(
            &mut b,
            &p::S2cAssistantConfigChangedArgs {
                config_version: CONFIG_SCHEMA_VERSION,
                config_revision: 13,
                validated_config: Some(config),
                ..Default::default()
            },
        );
        let root = p::S2cWrapper::create(
            &mut b,
            &p::S2cWrapperArgs {
                msg_type: p::AnyS2c::S2cAssistantConfigChanged,
                msg: Some(changed.as_union_value()),
            },
        );
        b.finish_size_prefixed(root, None);
        // Act
        let decoded = decode_s2c(b.finished_data());
        // Assert
        let S2cKind::AssistantConfigChanged {
            config_version,
            config_revision,
            validated_config,
            ..
        } = decoded
        else {
            panic!("config change")
        };
        assert_eq!(
            (config_version, config_revision),
            (CONFIG_SCHEMA_VERSION, 13)
        );
        assert_eq!(validated_config.medicine, Default::default());
        assert_eq!(validated_config.meditation, Default::default());
        let actual = validated_config.escape;
        assert_eq!(actual.enabled, bits & 1 != 0);
        assert_eq!(actual.green, bits & 2 != 0);
        assert_eq!(actual.blue, bits & 4 != 0);
        assert_eq!(actual.purple, bits & 8 != 0);
        assert_eq!(actual.gold, bits & 16 != 0);
    }
}

#[test]
fn incoming_auto_mount_scalar_does_not_enable_absent_protection_tables() {
    for auto_mount in [false, true] {
        // Arrange: generated server packet, not a client encoder roundtrip.
        let mut b = flatbuffers::FlatBufferBuilder::new();
        let config = p::AssistantConfig::create(
            &mut b,
            &p::AssistantConfigArgs {
                auto_mount,
                ..Default::default()
            },
        );
        let changed = p::S2cAssistantConfigChanged::create(
            &mut b,
            &p::S2cAssistantConfigChangedArgs {
                config_version: CONFIG_SCHEMA_VERSION,
                config_revision: 14,
                validated_config: Some(config),
                ..Default::default()
            },
        );
        let root = p::S2cWrapper::create(
            &mut b,
            &p::S2cWrapperArgs {
                msg_type: p::AnyS2c::S2cAssistantConfigChanged,
                msg: Some(changed.as_union_value()),
            },
        );
        b.finish_size_prefixed(root, None);
        // Act
        let decoded = decode_s2c(b.finished_data());
        // Assert
        let S2cKind::AssistantConfigChanged {
            validated_config, ..
        } = decoded
        else {
            panic!("config change")
        };
        assert_eq!(validated_config.auto_mount, auto_mount);
        assert_eq!(validated_config.medicine, Default::default());
        assert_eq!(validated_config.meditation, Default::default());
        assert_eq!(validated_config.escape, Default::default());
    }
}
