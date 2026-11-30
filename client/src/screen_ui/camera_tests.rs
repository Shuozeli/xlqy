use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::ui::IsDefaultUiCamera;
use bevy_egui::PrimaryEguiContext;

use super::{spawn_ui_camera, UI_CAMERA_ORDER};
use crate::runtime_config::world_compositing::WorldCompositing;

fn cameras_after_setup(path: WorldCompositing) -> (World, Entity) {
    let mut world = World::new();
    let world_camera = world.spawn((Camera2d, path)).id();
    world.run_system_once(spawn_ui_camera).unwrap();
    (world, world_camera)
}

#[test]
fn source_gamma_world_gets_a_separate_ui_camera_with_the_egui_context() {
    // Arrange / Act
    let (mut world, world_camera) = cameras_after_setup(WorldCompositing::SourceGamma);

    // Assert
    let ui: Vec<_> = world
        .query_filtered::<(Entity, &Camera), (With<PrimaryEguiContext>, With<IsDefaultUiCamera>)>()
        .iter(&world)
        .map(|(entity, camera)| (entity, camera.order))
        .collect();
    assert_eq!(ui.len(), 1);
    assert_ne!(ui[0].0, world_camera);
    assert_eq!(ui[0].1, UI_CAMERA_ORDER);
    assert_eq!(world.query::<&Camera>().iter(&world).count(), 2);
}

#[test]
fn linear_fallback_keeps_one_camera_carrying_the_egui_context() {
    // Arrange / Act
    let (mut world, world_camera) = cameras_after_setup(WorldCompositing::LinearFallback);

    // Assert
    assert_eq!(world.query::<&Camera>().iter(&world).count(), 1);
    assert!(world.entity(world_camera).contains::<PrimaryEguiContext>());
}
