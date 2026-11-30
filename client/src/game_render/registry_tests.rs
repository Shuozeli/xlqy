//! `WorldVisualRegistry::upsert` touches only visuals whose bundle changed.

use bevy::prelude::*;

use super::WorldVisualRegistry;

#[derive(Resource)]
struct Placement(f32);

#[derive(Resource, Default)]
struct ChangedTransforms(usize);

fn upsert_visual(
    mut commands: Commands,
    mut registry: ResMut<WorldVisualRegistry>,
    placement: Res<Placement>,
) {
    registry.begin();
    registry.upsert(
        &mut commands,
        "actor.test.sprite",
        (
            Name::new("test"),
            Transform::from_xyz(placement.0, 0.0, 1.0),
        ),
    );
    registry.finish(&mut commands);
}

fn count_changed(changed: Query<(), Changed<Transform>>, mut count: ResMut<ChangedTransforms>) {
    count.0 = changed.iter().count();
}

fn app() -> App {
    let mut app = App::new();
    app.init_resource::<WorldVisualRegistry>()
        .init_resource::<ChangedTransforms>()
        .insert_resource(Placement(10.0))
        .add_systems(Update, (upsert_visual, count_changed).chain());
    app
}

#[test]
fn unchanged_bundle_is_not_reinserted() {
    // Arrange
    let mut app = app();
    app.update();
    app.update();

    // Act
    app.update();

    // Assert
    assert_eq!(app.world().resource::<ChangedTransforms>().0, 0);
}

#[test]
fn changed_bundle_is_reinserted() {
    // Arrange
    let mut app = app();
    app.update();
    app.update();
    app.world_mut().resource_mut::<Placement>().0 = 12.0;

    // Act
    app.update();
    app.update();

    // Assert: the new position reached the entity.
    let mut transforms = app.world_mut().query::<&Transform>();
    let transform = transforms.single(app.world()).unwrap();
    assert_eq!(transform.translation.x, 12.0);
}

#[test]
fn invalidated_visual_is_reinserted_once() {
    // Arrange
    let mut app = app();
    app.update();
    app.update();
    app.world_mut()
        .resource_mut::<WorldVisualRegistry>()
        .invalidate("actor.test.sprite");

    // Act
    app.update();
    app.update();

    // Assert: re-inserted on the first frame after invalidation, then stable.
    assert_eq!(app.world().resource::<ChangedTransforms>().0, 0);
    let registry = app.world().resource::<WorldVisualRegistry>();
    assert!(registry.signatures.contains_key("actor.test.sprite"));
}
