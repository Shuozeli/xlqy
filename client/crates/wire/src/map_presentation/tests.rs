use flatbuffers::FlatBufferBuilder;
use xlqy_core::{MapPresentation, MapPresentationEvent, MapPresentationKind};

use crate::decode::{decode_s2c, S2cKind};
use crate::proto::wrapper::xlqy3::proto as p;

fn presentation_frame(kind: p::MapPresentationKind, definition_id: &str) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let event_id = builder.create_string("task-map-presentation/7");
    let map_id = builder.create_string("杭州城");
    let definition_id = builder.create_string(definition_id);
    let presentation = p::S2cMapPresentation::create(
        &mut builder,
        &p::S2cMapPresentationArgs {
            event_id: Some(event_id),
            map_id: Some(map_id),
            kind,
            definition_id: Some(definition_id),
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cMapPresentation,
            msg: Some(presentation.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

fn level_up_frame(level: u8, base_pts: i32) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let level_up = p::S2cLevelUp::create(&mut builder, &p::S2cLevelUpArgs { level, base_pts });
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cLevelUp,
            msg: Some(level_up.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

#[test]
fn weather_layer_decodes_into_a_typed_map_presentation() {
    // Arrange
    let frame = presentation_frame(p::MapPresentationKind::WeatherLayer, "效果/天气/002");

    // Act
    let decoded = decode_s2c(&frame);

    // Assert
    assert!(matches!(
        decoded,
        S2cKind::MapPresentation {
            ref event_id,
            ref map_id,
            kind: MapPresentationKind::WeatherLayer,
            ref definition_id,
        } if event_id == "task-map-presentation/7"
            && map_id == "杭州城"
            && definition_id == "效果/天气/002"
    ));
}

#[test]
fn self_attached_effect_becomes_an_inbox_presentation_event() {
    // Arrange
    let frame = presentation_frame(p::MapPresentationKind::SelfAttachedEffect, "效果/结婚/005");

    // Act
    let event = decode_s2c(&frame).into_map_presentation();

    // Assert
    assert_eq!(
        event,
        Some(MapPresentationEvent::Presentation(MapPresentation {
            event_id: "task-map-presentation/7".into(),
            map_id: "杭州城".into(),
            kind: MapPresentationKind::SelfAttachedEffect,
            definition_id: "效果/结婚/005".into(),
        }))
    );
}

#[test]
fn unspecified_map_presentation_kind_fails_closed() {
    // Arrange
    let frame = presentation_frame(p::MapPresentationKind::Unspecified, "效果/天气/001");

    // Act
    let decoded = decode_s2c(&frame);

    // Assert
    assert!(matches!(decoded, S2cKind::Invalid(_)));
}

#[test]
fn map_presentation_without_a_definition_fails_closed() {
    // Arrange
    let frame = presentation_frame(p::MapPresentationKind::WeatherLayer, "");

    // Act
    let decoded = decode_s2c(&frame);

    // Assert
    assert!(matches!(decoded, S2cKind::Invalid(_)));
}

#[test]
fn level_up_decodes_level_and_unspent_points() {
    // Arrange
    let frame = level_up_frame(21, 5);

    // Act
    let event = decode_s2c(&frame).into_map_presentation();

    // Assert
    assert_eq!(
        event,
        Some(MapPresentationEvent::LevelUp {
            level: 21,
            base_pts: 5
        })
    );
}

#[test]
fn other_messages_are_not_map_presentations() {
    // Arrange
    let kind = S2cKind::Other(0);

    // Act
    let event = kind.into_map_presentation();

    // Assert
    assert_eq!(event, None);
}
