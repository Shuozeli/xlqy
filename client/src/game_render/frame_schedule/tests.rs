use super::{configure, WorldFrameSet};
use bevy::prelude::*;

#[derive(Resource, Default)]
struct Motion {
    moving: bool,
    generation: u32,
}

#[derive(Resource, Default)]
struct Rendered(Vec<(u32, bool)>);

fn advance(mut motion: ResMut<Motion>) {
    motion.generation += 1;
    motion.moving = !motion.moving;
}

fn project(motion: Res<Motion>, mut rendered: ResMut<Rendered>) {
    rendered.0.push((motion.generation, motion.moving));
}

#[test]
fn projection_uses_current_motion_even_when_registered_first() {
    // Arrange: two independently registered chains, as in the game plugins.
    let mut app = App::new();
    app.init_resource::<Motion>().init_resource::<Rendered>();
    configure(&mut app);
    app.add_systems(Update, project.in_set(WorldFrameSet::Projection));
    app.add_systems(Update, advance.in_set(WorldFrameSet::Movement));
    // Act
    app.update();
    // Assert: never pair the new moving state with generation-zero standing.
    assert_eq!(app.world().resource::<Rendered>().0, [(1, true)]);
}

#[test]
fn waypoint_stop_and_restart_are_projected_in_the_same_tick() {
    // Arrange
    let mut app = App::new();
    app.init_resource::<Motion>().init_resource::<Rendered>();
    configure(&mut app);
    app.add_systems(Update, advance.in_set(WorldFrameSet::Movement));
    app.add_systems(Update, project.in_set(WorldFrameSet::Projection));
    // Act: run a deterministic start / pause / restart / stop sequence.
    for _ in 0..4 {
        app.update();
    }
    // Assert
    assert_eq!(
        app.world().resource::<Rendered>().0,
        [(1, true), (2, false), (3, true), (4, false)]
    );
}
