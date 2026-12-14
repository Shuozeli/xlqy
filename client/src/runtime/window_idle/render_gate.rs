//! Skips Bevy's whole render sub-app while nothing is drawn.
//!
//! Both halves must be skipped together: extraction copies the main world's
//! state into the render world, and the render schedule consumes it. Nothing
//! is lost by the gap. Entity spawns wait in the main world's sync queue,
//! image events wait because `AssetEventSystems` does not run either
//! (`super::gate_engine_sets`), and everything else is compared or rebuilt on
//! the next extraction.

use bevy::app::AppLabel;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::time::TimeSender;

use super::WindowIdle;

/// Render world: this update is not drawn.
#[derive(Resource, Default)]
pub(super) struct SkipFrame(pub(super) bool);

/// Runs the engine's own render schedule when the frame is drawn.
#[derive(ScheduleLabel, Debug, Hash, PartialEq, Eq, Clone)]
struct DrawnFrame;

pub(super) fn install(app: &mut App) {
    install_on(app, RenderApp);
}

/// Wrap the sub-app `label`; a build without it (no renderer) is left alone.
pub(super) fn install_on(app: &mut App, label: impl AppLabel) {
    let Some(render) = app.get_sub_app_mut(label) else {
        return;
    };
    let mut extract = render.take_extract();
    let schedule = render.update_schedule;
    render
        .init_resource::<SkipFrame>()
        .set_extract(move |main, render| {
            let draws = main
                .get_resource::<WindowIdle>()
                .is_none_or(WindowIdle::draws);
            render.resource_mut::<SkipFrame>().0 = !draws;
            if let Some(extract) = extract.as_mut().filter(|_| draws) {
                extract(main, render);
            }
        });
    render.add_systems(DrawnFrame, move |world: &mut World| {
        if world.resource::<SkipFrame>().0 {
            send_time(world);
        } else if let Some(schedule) = schedule {
            world.run_schedule(schedule);
        }
    });
    render.update_schedule = Some(DrawnFrame.intern());
}

/// The engine's clock is the time each render pass finished, sent to the main
/// world; without it `time_system` warns on every update.
fn send_time(world: &World) {
    if let Some(sender) = world.get_resource::<TimeSender>() {
        let _ = sender.0.try_send(Instant::now());
    }
}
