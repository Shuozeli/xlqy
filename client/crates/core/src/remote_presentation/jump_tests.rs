use super::RemotePresentation;
use crate::jump::PlayerJump;
use crate::Entity;

fn jumper(x: i64, y: i64) -> Entity {
    Entity {
        id: "entity/player/远方".into(),
        kind: "player".into(),
        x,
        y,
        state: 1,
        ..Default::default()
    }
}

fn jump() -> PlayerJump {
    PlayerJump {
        entity_id: "entity/player/远方".into(),
        from: (100, 100),
        to: (500, 100),
    }
}

fn presentation_at(now_ms: u64) -> RemotePresentation {
    let mut presentation = RemotePresentation::default();
    presentation.set_map("map");
    presentation.apply_jump(&jump(), now_ms);
    presentation
}

#[test]
fn a_remote_jump_is_drawn_lifted_on_its_arc_in_the_jump_state() {
    // Arrange: eight ticks in, frame 4 at the frame-3 offset, lifted 64.
    let mut presentation = presentation_at(1_000);
    let mut entities = vec![jumper(450, 100)];

    // Act
    let points = presentation.project("map", &mut entities, 1_000 + 8 * 40);

    // Assert
    assert_eq!((points[0].x, points[0].y), (250.0, 36.0));
    assert_eq!(presentation.jump_lift("entity/player/远方", 1_000 + 8 * 40), 64);
    assert_eq!(entities[0].state, 6);
    assert_eq!(entities[0].direction, 6);
}

#[test]
fn a_landed_remote_jump_rests_at_the_authoritative_position() {
    // Arrange
    let mut presentation = presentation_at(1_000);
    let mut entities = vec![jumper(450, 100)];

    // Act
    let points = presentation.project("map", &mut entities, 1_000 + 20 * 40);

    // Assert
    assert_eq!((points[0].x, points[0].y), (450.0, 100.0));
    assert_eq!(entities[0].state, 1);
}

#[test]
fn a_dead_jumper_stops_its_arc() {
    // Arrange
    let mut presentation = presentation_at(1_000);
    let mut entities = vec![jumper(100, 100)];
    entities[0].state = 8;

    // Act
    let points = presentation.project("map", &mut entities, 1_100);

    // Assert
    assert_eq!((points[0].x, points[0].y), (100.0, 100.0));
    assert_eq!(entities[0].state, 8);
}
