//! Per-actor render bookkeeping is bounded by the actors in view.
//!
//! Every remote actor `spawn` draws is tracked by id (its state-entry time and
//! its 尸体=0 fade). Source-script spawns get a fresh id each time
//! (`npc-spawn/source-script/<uuid>`) and a long session sees thousands of
//! distinct actors, so the tracking must forget actors the snapshot no longer
//! carries; otherwise it grows for the whole session (「玩久了就卡住了」).

use bevy::prelude::*;

use super::spawn;
use crate::game_render::WorldVisualRegistry;
use crate::{preparation_lifecycle::CastPreparation, ui, ActorOverlayDebug, Combat, Walker};
use xlqy_core::RemoteMotionPoint;

#[derive(Resource, Default)]
struct Frame(u32);

fn world_with_one_new_actor(frame: u32) -> ui::WorldSnapshot {
    let mut world = ui::WorldSnapshot::default();
    world.entities.push(ui::Entity {
        id: format!("entity/npc-spawn/source-script/{frame:08}"),
        name: "山贼".into(),
        kind: "enemy".into(),
        x: 100,
        y: 100,
        hp: 10,
        hp_max: 10,
        // Every second actor is seen dying: both tracking branches run.
        state: if frame % 2 == 0 { 0 } else { 8 },
        ..Default::default()
    });
    world
}

fn draw_frame(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut registry: ResMut<WorldVisualRegistry>,
    mut frame: ResMut<Frame>,
) {
    frame.0 += 1;
    let world = world_with_one_new_actor(frame.0);
    let positions = [RemoteMotionPoint { x: 100.0, y: 100.0 }];
    registry.begin();
    spawn(
        &mut commands,
        &assets,
        &world,
        &Walker::default(),
        &positions,
        &[0],
        None,
        1.0,
        f64::from(frame.0) * 0.04,
        u64::from(frame.0) * 40,
        &mut CastPreparation::default(),
        &[0.0],
        &[],
        0.0,
        &ActorOverlayDebug::default(),
        &mut Combat::default(),
        &[false; 26],
        false,
        &Default::default(),
        &mut registry,
        &Handle::default(),
    );
    registry.finish(&mut commands);
}

#[test]
fn actors_that_left_the_snapshot_are_forgotten() {
    // Arrange: each frame shows one actor never seen before.
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Image>()
        .init_asset::<Font>()
        .init_resource::<WorldVisualRegistry>()
        .init_resource::<Frame>()
        .add_systems(Update, draw_frame);

    // Act
    for _ in 0..200 {
        app.update();
    }

    // Assert: only the actor in view is still tracked.
    let census = app.world().resource::<WorldVisualRegistry>().census();
    assert!(census.actor_states <= 1, "{census:?}");
    assert!(census.corpse_fade <= 1, "{census:?}");
    assert!(census.one_shot_clips <= 3, "{census:?}");
}
