use super::{decode, encode};
use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::FlatBufferBuilder;
use xlqy_core::assistant::chat::Config;

#[test]
fn ordered_blank_and_duplicate_lines_survive_typed_round_trip() {
    // Arrange
    let config = Config {
        enabled: false,
        channel: 4,
        interval_seconds: 10,
        lines: vec!["测试".into(), "".into(), "测试".into()],
    };
    let mut b = FlatBufferBuilder::new();
    // Act
    let root = encode(&mut b, &config);
    b.finish(root, None);
    let decoded = decode(Some(
        flatbuffers::root::<p::AssistantChatConfig>(b.finished_data()).unwrap(),
    ));
    // Assert
    assert_eq!(decoded, config);
}

#[test]
fn missing_table_is_source_default_with_no_message_to_send() {
    // Arrange
    let absent = None;
    // Act
    let config = decode(absent);
    // Assert
    assert_eq!(config, Config::default());
    assert!(config.lines.is_empty());
}

#[test]
fn public_config_encoder_includes_chat_table_and_exact_version() {
    // Arrange
    let state = crate::AssistantConfigState {
        chat: Config {
            enabled: false,
            channel: 3,
            interval_seconds: 20,
            lines: vec!["甲".into(), "".into(), "乙".into()],
        },
        ..Default::default()
    };
    // Act
    let bytes = crate::encode_assistant_config(
        1,
        0,
        0,
        7,
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        &state,
    );
    let root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let message = root.msg_as_c2s_assistant_update_config().unwrap();
    // Assert
    assert_eq!(
        message.config_version(),
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION
    );
    assert_eq!(decode(message.config().unwrap().chat()), state.chat);
}
