use xlqy_core::assistant::CONFIG_SCHEMA_VERSION;
use xlqy_wire::{proto::wrapper::xlqy3::proto as p, *};

#[test]
fn outgoing_config_carries_the_life_display_flag() {
    for show_life in [false, true] {
        // Arrange
        let config = AssistantConfigState {
            show_life,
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
        assert_eq!(actual.show_life(), show_life);
    }
}

fn config_changed(show_life: Option<bool>) -> Vec<u8> {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let mut args = p::AssistantConfigArgs::default();
    if let Some(show_life) = show_life {
        args.show_life = show_life;
    }
    let config = p::AssistantConfig::create(&mut builder, &args);
    let changed = p::S2cAssistantConfigChanged::create(
        &mut builder,
        &p::S2cAssistantConfigChangedArgs {
            config_version: CONFIG_SCHEMA_VERSION,
            config_revision: 5,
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
    builder.finished_data().to_vec()
}

fn decoded_show_life(bytes: &[u8]) -> bool {
    let S2cKind::AssistantConfigChanged {
        validated_config, ..
    } = decode_s2c(bytes)
    else {
        panic!("config change")
    };
    validated_config.show_life
}

#[test]
fn incoming_life_display_off_is_decoded() {
    // Arrange
    let bytes = config_changed(Some(false));

    // Act
    let show_life = decoded_show_life(&bytes);

    // Assert
    assert!(!show_life);
}

#[test]
fn incoming_config_without_the_field_keeps_the_schema_default_on() {
    // Arrange
    let bytes = config_changed(None);

    // Act
    let show_life = decoded_show_life(&bytes);

    // Assert
    assert!(show_life);
}
