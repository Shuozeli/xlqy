use xlqy_core::assistant::CONFIG_SCHEMA_VERSION;
use xlqy_wire::{proto::wrapper::xlqy3::proto as p, *};

#[test]
fn outgoing_basic_and_efficiency_fields_are_independent() {
    for (auto_repair, auto_identify, auto_open_package, enabled, interval_seconds) in [
        (false, false, false, false, 60),
        (true, false, false, false, 60),
        (false, true, false, false, 60),
        (false, false, true, false, 60),
        (true, true, true, true, -7),
    ] {
        // Arrange
        let config = AssistantConfigState {
            auto_repair,
            auto_identify,
            auto_open_package,
            efficiency: xlqy_core::assistant::protection::EfficiencyConfig {
                enabled,
                interval_seconds,
            },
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
        assert_eq!(actual.auto_repair(), auto_repair);
        assert_eq!(actual.auto_identify(), auto_identify);
        assert_eq!(actual.auto_open_package(), auto_open_package);
        let efficiency = actual.efficiency().unwrap();
        assert_eq!(efficiency.enabled(), enabled);
        assert_eq!(efficiency.interval_seconds(), interval_seconds);
    }
}

#[test]
fn incoming_maintenance_flags_decode_without_changing_other_settings() {
    // Arrange
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let efficiency = p::AssistantEfficiencyConfig::create(
        &mut builder,
        &p::AssistantEfficiencyConfigArgs {
            enabled: true,
            interval_seconds: 30,
        },
    );
    let config = p::AssistantConfig::create(
        &mut builder,
        &p::AssistantConfigArgs {
            auto_repair: true,
            auto_identify: true,
            auto_open_package: true,
            auto_team: false,
            efficiency: Some(efficiency),
            ..Default::default()
        },
    );
    let changed = p::S2cAssistantConfigChanged::create(
        &mut builder,
        &p::S2cAssistantConfigChangedArgs {
            config_version: CONFIG_SCHEMA_VERSION,
            config_revision: 13,
            validated_config: Some(config),
            ..Default::default()
        },
    );
    let root = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAssistantConfigChanged,
            msg: Some(changed.as_union_value()),
        },
    );
    builder.finish_size_prefixed(root, None);

    // Act
    let decoded = decode_s2c(builder.finished_data());

    // Assert
    let S2cKind::AssistantConfigChanged {
        validated_config, ..
    } = decoded
    else {
        panic!("config change")
    };
    assert!(validated_config.auto_repair);
    assert!(validated_config.auto_identify);
    assert!(validated_config.auto_open_package);
    assert!(!validated_config.auto_team);
    assert!(validated_config.efficiency.enabled);
    assert_eq!(validated_config.efficiency.interval_seconds, 30);
}
