//! A stage for automated runs (cargo feature `stage`, never in a package):
//! the game draws into a picture instead of a window, a script gives the
//! input over a local connection, and picture and sound can be recorded.
//!
//! It opens no window and does not touch the pointer, the keyboard or the
//! sound of the computer. Everything else is the game that players run.
//!
//! `XLQY_STAGE=<width>x<height>` turns it on, `XLQY_STAGE_PORT` is the port on
//! 127.0.0.1. The commands are in `remote.rs`.

mod input;
mod pace;
mod picture;
mod recording;
mod remote;
pub(super) mod sound;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use bevy::app::PluginGroupBuilder;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::winit::{WinitPlugin, WinitSettings};
use bevy_egui::input::HoveredNonWindowEguiContext;
use bevy_egui::PrimaryEguiContext;

/// Frames in a second, on a timer that does not drift: a recording has the
/// same rate and needs no frame twice while the game keeps up.
const RATE: u32 = 60;

/// Finished frames; a reader waits for some to pass to get a new report.
static FRAMES: AtomicU64 = AtomicU64::new(0);

/// The tick that the frame in work belongs to; a recording is timed by it.
static TICK: AtomicU64 = AtomicU64::new(0);

static SIZE: LazyLock<Option<(u32, u32)>> =
    LazyLock::new(|| parse_size(&std::env::var("XLQY_STAGE").ok()?));

fn parse_size(raw: &str) -> Option<(u32, u32)> {
    let (width, height) = raw.split_once('x')?;
    let side = |raw: &str| raw.parse().ok().filter(|side| (320..=7680).contains(side) && side % 2 == 0);
    Some((side(width)?, side(height)?))
}

pub(crate) fn size() -> Option<(u32, u32)> {
    *SIZE
}

/// The picture that the cameras draw into.
#[derive(Resource)]
struct Picture(Handle<Image>);

pub(crate) fn without_window(plugins: PluginGroupBuilder) -> PluginGroupBuilder {
    if size().is_some() {
        plugins.disable::<WinitPlugin>()
    } else {
        plugins
    }
}

pub(super) fn install(app: &mut App) -> Result<(), String> {
    if size().is_none() {
        return Ok(());
    }
    let commands = remote::listen()?;
    app.insert_resource(WinitSettings::continuous())
        .insert_resource(input::Script::new(commands))
        .add_systems(
            PostStartup,
            draw_into_picture.after(crate::runtime_config::world_compositing::CamerasReady),
        )
        .add_systems(
            PreUpdate,
            input::play
                .before(bevy::input::InputSystems)
                .before(bevy_egui::EguiPreUpdateSet::ProcessInput),
        )
        .add_systems(Last, recording::note_frame);
    app.set_runner(run);
    Ok(())
}

fn draw_into_picture(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    cameras: Query<(Entity, Has<PrimaryEguiContext>), With<Camera2d>>,
) {
    let (width, height) = size().expect("the stage is on");
    let mut image = Image::new_target_texture(width, height, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let picture = images.add(image);
    for (camera, windows) in &cameras {
        commands.entity(camera).insert(RenderTarget::Image(picture.clone().into()));
        if windows {
            commands.insert_resource(HoveredNonWindowEguiContext(camera));
        }
    }
    commands.insert_resource(Picture(picture));
}

/// A program without a window counts as background work on macOS, and a busy
/// computer stops it for up to 80 ms at a time. The game with its window is
/// an application in front; the stage has to say so.
#[cfg(target_os = "macos")]
fn count_as_application_in_front() {
    const CATEGORY_POLICY: u32 = 1;
    const FOREGROUND_APPLICATION: i32 = 1;
    extern "C" {
        static mach_task_self_: u32;
        fn task_policy_set(task: u32, flavor: u32, policy: *const i32, count: u32) -> i32;
    }
    // SAFETY: a policy of this flavor is one integer.
    unsafe { task_policy_set(mach_task_self_, CATEGORY_POLICY, &FOREGROUND_APPLICATION, 1) };
}

fn run(mut app: App) -> AppExit {
    while app.plugins_state() == bevy::app::PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    let start = Instant::now();
    let mut tick: u64 = 0;
    loop {
        let began = Instant::now();
        app.update();
        pace::note(began, began.elapsed());
        FRAMES.fetch_add(1, Ordering::Release);
        if let Some(exit) = app.should_exit() {
            return exit;
        }
        // The next tick that is still to come; a slow frame skips some.
        tick = (tick + 1).max(tick_at(start.elapsed()));
        // Again and again: the window library changes it while it starts.
        #[cfg(target_os = "macos")]
        if tick % u64::from(RATE) == 0 {
            count_as_application_in_front();
        }
        TICK.store(tick, Ordering::Relaxed);
        let due = start + Duration::from_secs_f64(tick as f64 / f64::from(RATE));
        // A sleep may take a millisecond longer than asked.
        let left = due.saturating_duration_since(Instant::now());
        std::thread::sleep(left.saturating_sub(Duration::from_millis(2)));
        while Instant::now() < due {
            std::hint::spin_loop();
        }
    }
}

fn tick_at(elapsed: Duration) -> u64 {
    (elapsed.as_secs_f64() * f64::from(RATE)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_of_the_stage_is_two_sensible_numbers() {
        // Arrange
        let raw = ["2560x1440", "0x600", "800", "800x600x1", ""];

        // Act
        let sizes = raw.map(parse_size);

        // Assert
        assert_eq!(sizes, [Some((2560, 1440)), None, None, None, None]);
    }
}
