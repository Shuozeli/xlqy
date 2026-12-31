//! The game window as the system sees it: whether the player minimised or
//! hid it, and how often to draw (docs/desktop-minimised.md,
//! `runtime::frame_cap`).

mod pacing;

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use bevy::app::MainScheduleOrder;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::time::TimeSystems;
use bevy::window::PrimaryWindow;
use bevy::winit::{UpdateMode, WinitSettings, WINIT_WINDOWS};

use crate::runtime::window_idle::WindowIdle;
use pacing::Pacer;

/// The original game's tick: how often a hidden game goes on.
const HIDDEN_TICK: Duration = Duration::from_millis(40);

static FRAME_CAP: AtomicU32 = AtomicU32::new(60);

pub(crate) fn set_frame_cap(fps: u32) {
    FRAME_CAP.store(fps, Ordering::Relaxed);
}

/// Minimised, or hidden with Cmd+H. A window behind others still counts as
/// shown: players watch several games side by side.
pub(crate) fn hidden(_main_thread: &NonSendMarker) -> bool {
    application_hidden()
        || WINIT_WINDOWS.with_borrow(|windows| {
            let mut windows = windows.windows.values();
            windows.next().is_some_and(|window| window.is_minimized() == Some(true))
        })
}

#[cfg(target_os = "macos")]
fn application_hidden() -> bool {
    objc2::MainThreadMarker::new().is_some_and(|main_thread| {
        objc2_app_kit::NSApplication::sharedApplication(main_thread).isHidden()
    })
}

#[cfg(not(target_os = "macos"))]
fn application_hidden() -> bool {
    false
}

/// Runs after `Last`, when the engine has copied window changes to the
/// system.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct AfterWindowChanges;

pub(crate) fn install(app: &mut App) {
    app.init_schedule(AfterWindowChanges)
        .add_systems(First, (show_to_engine, pace).chain().before(TimeSystems))
        .add_systems(AfterWindowChanges, keep_ticking_while_hidden);
    app.world_mut()
        .resource_mut::<MainScheduleOrder>()
        .insert_after(Last, AfterWindowChanges);
}

/// Windows sends no repaint to a minimised window, and the engine waits for
/// one before its next update. It updates on the timer alone when it
/// believes that no window is visible, so a hidden window says so between
/// two updates. The change is never marked, so the real window is untouched.
fn keep_ticking_while_hidden(
    idle: Res<WindowIdle>,
    mut settings: ResMut<WinitSettings>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut ticking: Local<Option<WinitSettings>>,
) {
    let hidden = !idle.draws();
    if hidden {
        for mut window in &mut windows {
            window.bypass_change_detection().visible = false;
        }
        if ticking.is_none() {
            *ticking = Some(settings.clone());
            let tick = UpdateMode::Reactive {
                wait: HIDDEN_TICK,
                react_to_device_events: false,
                react_to_user_events: false,
                react_to_window_events: true,
            };
            settings.focused_mode = tick;
            settings.unfocused_mode = tick;
        }
    } else if let Some(shown) = ticking.take() {
        *settings = shown;
    }
}

fn show_to_engine(mut windows: Query<&mut Window, With<PrimaryWindow>>, idle: Res<WindowIdle>) {
    if idle.draws() {
        return;
    }
    for mut window in &mut windows {
        window.bypass_change_detection().visible = true;
    }
}

/// Hold a frame back until the cap allows it, or a hidden update until its
/// tick (a requested redraw would otherwise bring one early).
fn pace(
    _main_thread: NonSendMarker,
    idle: Res<WindowIdle>,
    mut pacer: Local<Pacer>,
    mut refresh: Local<Option<(Instant, f64)>>,
    mut last_tick: Local<Option<Instant>>,
) {
    let now = Instant::now();
    if !idle.draws() {
        let tick = last_tick.map_or(now, |last| last + HIDDEN_TICK);
        std::thread::sleep(tick.saturating_duration_since(now));
        *last_tick = Some(tick.max(now));
        return;
    }
    *last_tick = None;
    let hertz = match *refresh {
        Some((read, hertz)) if now.duration_since(read) < Duration::from_secs(2) => hertz,
        _ => {
            let hertz = display_hertz();
            *refresh = Some((now, hertz));
            hertz
        }
    };
    let wait = pacer.wait(now, hertz, f64::from(FRAME_CAP.load(Ordering::Relaxed)));
    if !wait.is_zero() {
        std::thread::sleep(wait);
    }
    pacer.started(Instant::now());
}

fn display_hertz() -> f64 {
    let millihertz = WINIT_WINDOWS.with_borrow(|windows| {
        windows
            .windows
            .values()
            .next()
            .and_then(|window| window.current_monitor())
            .and_then(|monitor| monitor.refresh_rate_millihertz())
    });
    millihertz.map_or(60.0, |millihertz| f64::from(millihertz) / 1_000.0)
}
