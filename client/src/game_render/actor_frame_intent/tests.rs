use super::ActorFrameIntent;
use bevy::prelude::*;
use xlqy_core::remote_presentation::RemotePresentation;
use xlqy_core::{ActorMotionPlan, Entity as Actor, MotionPlanSource};

#[test]
fn arrived_projection_is_observed_without_relabeling_server_state() {
    // Arrange: the server still has state=2, but its announced route has ended.
    let authority = Actor {
        id: "mantis".into(),
        kind: "enemy".into(),
        state: 2,
        direction: 6,
        ..Default::default()
    };
    let mut presentation = RemotePresentation::default();
    presentation.set_map("map");
    presentation.apply_plan(
        ActorMotionPlan {
            movement_id: 1,
            actor_id: "mantis".into(),
            map_id: "map".into(),
            server_started_at_ms: 1_000,
            from_x: 0,
            from_y: 0,
            waypoints: vec![(100, 0)],
            speed: 4,
            direction: 6,
            mounted: false,
            source: MotionPlanSource::Scripted,
            run_id: 0,
            assistant_runtime_revision: 0,
            requested_destination: None,
        },
        1_000,
    );
    let mut projected = vec![authority.clone()];
    // Act
    let positions = presentation.project("map", &mut projected, 2_500);
    let intent = ActorFrameIntent {
        state: Some(projected[0].state),
        direction: projected[0].direction,
        action: crate::game_render::actors::remote_entity_action(&projected[0])
            .unwrap_or("站立")
            .into(),
        requested_url: Some("http://host/sprite/standing?d=6&f=0".into()),
        world_position: [positions[0].x, positions[0].y],
    };
    // Assert: distinct facts, not a fake mismatch or a mutation of authority.
    assert_eq!(authority.state, 2);
    assert_eq!(intent.state, Some(1));
    assert_eq!(intent.action, "站立");
    assert_eq!(intent.world_position, [100.0, 0.0]);
}

#[test]
fn sprite_and_its_intent_are_replaced_as_one_entity_bundle() {
    // Arrange
    let mut world = World::new();
    let old = ActorFrameIntent {
        state: Some(7),
        direction: 2,
        action: "攻击".into(),
        requested_url: Some("http://host/attack".into()),
        world_position: [0.0, 0.0],
    };
    let id = world
        .spawn((Sprite::from_color(Color::BLACK, Vec2::ONE), old))
        .id();
    let next = ActorFrameIntent {
        state: Some(2),
        direction: 6,
        action: "跑步".into(),
        requested_url: Some("http://host/run".into()),
        world_position: [100.0, 0.0],
    };
    // Act
    world.entity_mut(id).insert((
        Sprite::from_color(Color::WHITE, Vec2::splat(2.0)),
        next.clone(),
    ));
    // Assert
    assert_eq!(world.get::<ActorFrameIntent>(id), Some(&next));
    assert_eq!(
        world.get::<Sprite>(id).unwrap().custom_size,
        Some(Vec2::splat(2.0))
    );
}
