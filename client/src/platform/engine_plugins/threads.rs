//! One thread plays the game, as in the browser; a second one hands its
//! pictures to the graphics card.
//!
//! The engine would share each frame's work among all cores. That work is 3
//! to 6 ms and is not done sooner that way (measured on Windows and macOS),
//! so the game keeps the order and the simplicity of one thread.
//!
//! The threads that make the next frame go before the background work of
//! other programs (`raise_this_thread`). A new thread does not take the class
//! over from the one that started it. The threads that decode pictures and
//! read files stay as they are.

use std::sync::Arc;

use bevy::app::{PluginGroupBuilder, TaskPoolPlugin};
use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel, SingleThreadedExecutor};
use bevy::prelude::*;
use bevy::render::RenderApp;
use xlqy_desktop_shell::raise_this_thread;

pub(super) fn one_for_the_game(plugins: PluginGroupBuilder) -> PluginGroupBuilder {
    let mut pools = TaskPoolPlugin::default();
    // For the render world, whose systems the engine wants to have a pool.
    let helper = &mut pools.task_pool_options.compute;
    helper.max_threads = 1;
    helper.on_thread_spawn = Some(Arc::new(raise_this_thread));
    plugins.set(pools).add(OneGameThread)
}

struct OneGameThread;

impl Plugin for OneGameThread {
    fn build(&self, _: &mut App) {}

    fn finish(&self, app: &mut App) {
        for (_, schedule) in app.world_mut().resource_mut::<Schedules>().iter_mut() {
            schedule.set_executor(SingleThreadedExecutor::new());
        }
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.update_schedule = render.update_schedule.map(|frame| on_raised(render, frame));
        }
    }
}

#[derive(ScheduleLabel, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Raised;

/// The engine starts its render thread itself and only runs the render
/// world's schedule there, so that schedule raises the thread it is on.
fn on_raised(app: &mut SubApp, frame: InternedScheduleLabel) -> InternedScheduleLabel {
    let mut schedule = Schedule::new(Raised);
    // Run by the calling thread itself, not by a pool.
    schedule.set_executor(SingleThreadedExecutor::new());
    schedule.add_systems(move |world: &mut World, mut raised: Local<bool>| {
        if !std::mem::replace(&mut raised, true) {
            raise_this_thread();
        }
        world.run_schedule(frame);
    });
    app.add_schedule(schedule);
    Raised.intern()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::{current, ThreadId};

    #[derive(ScheduleLabel, Clone, Copy, Debug, PartialEq, Eq, Hash)]
    struct Frame;

    #[test]
    fn every_system_of_the_game_runs_on_its_thread() {
        // Arrange
        let mut app = App::new();
        app.init_resource::<Frames>().add_plugins(OneGameThread);
        for _ in 0..8 {
            app.add_systems(Update, |mut frames: ResMut<Frames>| {
                frames.0.push(current().id());
            });
        }

        // Act
        app.finish();
        app.update();

        // Assert
        assert_eq!(app.world().resource::<Frames>().0, [current().id(); 8]);
    }

    #[derive(Resource, Default)]
    struct Frames(Vec<ThreadId>);

    #[test]
    fn the_frame_still_runs_once_each_time_on_the_calling_thread() {
        // Arrange
        let mut app = SubApp::new();
        app.init_resource::<Frames>();
        let mut frame = Schedule::new(Frame);
        frame.set_executor(SingleThreadedExecutor::new());
        frame.add_systems(|mut frames: ResMut<Frames>| frames.0.push(current().id()));
        app.add_schedule(frame);
        app.update_schedule = Some(on_raised(&mut app, Frame.intern()));

        // Act
        app.update();
        app.update();

        // Assert
        let here = current().id();
        assert_eq!(app.world().resource::<Frames>().0, [here, here]);
    }
}
