#![cfg(test)]
use super::codec;
use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::FlatBufferBuilder;
use xlqy_core::assistant::escape::Config;

#[test]
fn encoding_preserves_each_named_checkbox_for_all_32_combinations() {
    for bits in 0u8..32 {
        // Arrange
        let config = Config {
            enabled: bits & 1 != 0,
            green: bits & 2 != 0,
            blue: bits & 4 != 0,
            purple: bits & 8 != 0,
            gold: bits & 16 != 0,
        };
        let mut builder = FlatBufferBuilder::new();
        // Act
        let offset = codec::encode(&mut builder, &config);
        builder.finish(offset, None);
        let actual =
            flatbuffers::root::<p::AssistantEscapeConfig<'_>>(builder.finished_data()).unwrap();
        // Assert: generated accessors are independent of our decoder.
        assert_eq!(actual.enabled(), bits & 1 != 0);
        assert_eq!(actual.green(), bits & 2 != 0);
        assert_eq!(actual.blue(), bits & 4 != 0);
        assert_eq!(actual.purple(), bits & 8 != 0);
        assert_eq!(actual.gold(), bits & 16 != 0);
    }
}

#[test]
fn decoding_preserves_each_named_checkbox_for_all_32_combinations() {
    for bits in 0u8..32 {
        // Arrange: generated builder is independent of our encoder.
        let mut builder = FlatBufferBuilder::new();
        let offset = p::AssistantEscapeConfig::create(
            &mut builder,
            &p::AssistantEscapeConfigArgs {
                enabled: bits & 1 != 0,
                green: bits & 2 != 0,
                blue: bits & 4 != 0,
                purple: bits & 8 != 0,
                gold: bits & 16 != 0,
            },
        );
        builder.finish(offset, None);
        let wire =
            flatbuffers::root::<p::AssistantEscapeConfig<'_>>(builder.finished_data()).unwrap();
        // Act
        let actual = codec::decode(Some(wire));
        // Assert
        assert_eq!(actual.enabled, bits & 1 != 0);
        assert_eq!(actual.green, bits & 2 != 0);
        assert_eq!(actual.blue, bits & 4 != 0);
        assert_eq!(actual.purple, bits & 8 != 0);
        assert_eq!(actual.gold, bits & 16 != 0);
    }
}

#[test]
fn omitted_escape_table_cannot_enable_automatic_escape() {
    // Arrange
    let wire = None;
    // Act
    let config = codec::decode(wire);
    // Assert
    assert_eq!(config, Config::default());
    assert!(!config.enabled);
    assert!(!config.green && !config.blue && !config.purple && !config.gold);
}
