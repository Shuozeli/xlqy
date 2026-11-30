//! Platform routing of decoded map presentation messages into the inbox.

use super::*;
use xlqy_core::{MapPresentation, MapPresentationEvent, MapPresentationKind};

/// The inbox is process-wide; serialize the tests that drain it.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn routed_weather_and_level_up_reach_the_inbox_in_transport_order() {
    // Arrange
    let _serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
    MAP_PRESENTATION_INBOX.lock().unwrap().clear();
    let weather = xlqy_wire::S2cKind::MapPresentation {
        event_id: "weather/1".into(),
        map_id: "杭州城".into(),
        kind: MapPresentationKind::WeatherLayer,
        definition_id: "效果/天气/002".into(),
    };
    let level_up = xlqy_wire::S2cKind::LevelUp {
        level: 9,
        base_pts: 5,
    };

    // Act
    route_map_presentation(weather);
    route_map_presentation(level_up);

    // Assert
    let routed = std::mem::take(&mut *MAP_PRESENTATION_INBOX.lock().unwrap());
    assert_eq!(
        routed,
        vec![
            MapPresentationEvent::Presentation(MapPresentation {
                event_id: "weather/1".into(),
                map_id: "杭州城".into(),
                kind: MapPresentationKind::WeatherLayer,
                definition_id: "效果/天气/002".into(),
            }),
            MapPresentationEvent::LevelUp {
                level: 9,
                base_pts: 5
            },
        ]
    );
}

#[test]
fn routing_an_unrelated_message_leaves_the_inbox_empty() {
    // Arrange
    let _serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
    MAP_PRESENTATION_INBOX.lock().unwrap().clear();

    // Act
    route_map_presentation(xlqy_wire::S2cKind::Other(3));

    // Assert
    assert!(MAP_PRESENTATION_INBOX.lock().unwrap().is_empty());
}
