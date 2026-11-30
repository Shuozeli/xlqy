use xlqy_core::assistant::CONFIG_SCHEMA_VERSION;
use xlqy_wire::{proto::wrapper::xlqy3::proto as p, *};

#[test]
fn outgoing_auto_team_is_an_independent_basic_checkbox() {
    for auto_team in [false, true] {
        // Arrange
        let config = AssistantConfigState {
            auto_team,
            auto_mount: !auto_team,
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
        assert_eq!(actual.auto_team(), auto_team);
        assert_eq!(actual.auto_mount(), !auto_team);
    }
}

#[test]
fn incoming_auto_team_broadcast_updates_only_the_named_flag() {
    for auto_team in [false, true] {
        // Arrange: construct independent generated input, not an encoder roundtrip.
        let mut builder = flatbuffers::FlatBufferBuilder::new();
        let config = p::AssistantConfig::create(
            &mut builder,
            &p::AssistantConfigArgs {
                auto_team,
                auto_mount: !auto_team,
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
        assert_eq!(validated_config.auto_team, auto_team);
        assert_eq!(validated_config.auto_mount, !auto_team);
        assert_eq!(validated_config.medicine, Default::default());
        assert_eq!(validated_config.meditation, Default::default());
        assert_eq!(validated_config.escape, Default::default());
    }
}
