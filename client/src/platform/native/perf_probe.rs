//! Opt-in measurement run (`XLQY_NATIVE_PERF_OUT=<file>`), the native side of
//! `tools/perf/frame_pacing.mjs`: when the login screen and the first map
//! appeared, then every frame interval while standing, while walking the same
//! nine legs, and with the window minimised. One tab-separated line each:
//! `start <unix ms>`, `login|map|minimap|actors|… <ms since start>`,
//! `frame <phase> <ms>`. The login screen, the map and the restored window
//! are saved beside it as `<file>.<name>.png`. The game closes itself
//! afterwards.

use std::io::Write;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::time::TimeSystems;
use bevy::window::PrimaryWindow;

use crate::runtime::map_timeline as change_timeline;
use crate::screen_ui::ScreenUiTrace;

const SETTLE: Duration = Duration::from_secs(12);
const IDLE: Duration = Duration::from_secs(10);
const LEG: Duration = Duration::from_secs(6);
const MINIMISED: Duration = Duration::from_secs(10);
/// `frame_pacing.mjs`'s walk around the entry point.
const LEGS: [(f32, f32); 9] = [
    (1400.0, 0.0),
    (1400.0, 700.0),
    (0.0, 700.0),
    (-1400.0, 700.0),
    (-1400.0, 0.0),
    (-1400.0, -700.0),
    (0.0, -700.0),
    (1400.0, -700.0),
    (0.0, 0.0),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Login,
    Map,
    Settle,
    Pictured,
    Idle,
    Walk(usize),
    Minimised,
    Restored,
    Done,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Self::Login | Self::Map | Self::Settle | Self::Pictured => "load",
            Self::Idle => "idle",
            Self::Walk(_) => "walk",
            Self::Minimised => "minimised",
            Self::Restored | Self::Done => "restored",
        }
    }
}

#[derive(Resource)]
struct Probe {
    path: std::path::PathBuf,
    out: std::io::BufWriter<std::fs::File>,
    phase: Phase,
    since: Instant,
    last_frame: Option<Instant>,
    home: Vec2,
}

impl Probe {
    fn line(&mut self, text: std::fmt::Arguments) {
        let _ = writeln!(self.out, "{text}");
    }

    fn picture(&self, commands: &mut Commands, name: &str) {
        let mut path = self.path.clone().into_os_string();
        path.push(format!(".{name}.png"));
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(std::path::PathBuf::from(path)));
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.since = Instant::now();
        let _ = self.out.flush();
    }
}

pub(super) fn install(app: &mut App) {
    let Some(path) = std::env::var_os("XLQY_NATIVE_PERF_OUT") else {
        return;
    };
    let file = match std::fs::File::create(&path) {
        Ok(file) => file,
        Err(error) => return eprintln!("[perf] {error}"),
    };
    let mut probe = Probe {
        path: path.into(),
        out: std::io::BufWriter::new(file),
        phase: Phase::Login,
        since: Instant::now(),
        last_frame: None,
        home: Vec2::ZERO,
    };
    let loaded = change_timeline::now_ms();
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    probe.line(format_args!("start\t{}", epoch.as_millis() as f64 - loaded));
    app.insert_resource(probe)
        .add_systems(First, record_frame.after(TimeSystems))
        .add_systems(Last, advance);
}

fn record_frame(mut probe: ResMut<Probe>) {
    let now = Instant::now();
    if let Some(last) = probe.last_frame.replace(now) {
        let interval = now.duration_since(last).as_secs_f64() * 1_000.0;
        let phase = probe.phase.name();
        probe.line(format_args!("frame\t{phase}\t{interval:.2}"));
    }
}

fn advance(
    mut commands: Commands,
    mut probe: ResMut<Probe>,
    session: Res<crate::SessionFlow>,
    trace: Res<ScreenUiTrace>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) {
    let elapsed = probe.since.elapsed();
    match probe.phase {
        Phase::Login => {
            if session.0.screen != xlqy_app::SessionScreen::Login {
                probe.enter(Phase::Map);
            } else if login_drawn(&trace) {
                let now = change_timeline::now_ms();
                probe.line(format_args!("login\t{now:.1}"));
                probe.picture(&mut commands, "login");
                probe.enter(Phase::Map);
            }
        }
        Phase::Map => {
            let Some(timeline) = change_timeline::current() else {
                return;
            };
            if timeline.tiles_ms.is_none() || timeline.objects_ms.is_none() {
                return;
            }
            if let Some(world) = crate::FBS_WORLD.lock().unwrap().as_ref() {
                probe.home = Vec2::new(world.char.x as f32, world.char.y as f32);
            }
            probe.enter(Phase::Settle);
        }
        Phase::Settle if elapsed >= SETTLE => {
            report_map(&mut probe);
            probe.picture(&mut commands, "map");
            probe.enter(Phase::Pictured);
        }
        // Reading the picture back must not count as a slow frame.
        Phase::Pictured if elapsed >= Duration::from_secs(1) => probe.enter(Phase::Idle),
        Phase::Idle if elapsed >= IDLE => start_leg(&mut probe, 0),
        Phase::Walk(leg) if elapsed >= LEG => {
            if leg + 1 < LEGS.len() {
                start_leg(&mut probe, leg + 1);
            } else {
                for mut window in &mut windows {
                    window.set_minimized(true);
                }
                probe.enter(Phase::Minimised);
            }
        }
        Phase::Minimised if elapsed >= MINIMISED => {
            for mut window in &mut windows {
                window.set_minimized(false);
            }
            probe.enter(Phase::Restored);
        }
        Phase::Restored if elapsed >= LEG => {
            probe.picture(&mut commands, "restored");
            probe.enter(Phase::Done);
        }
        Phase::Done if elapsed >= Duration::from_secs(1) => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

/// The panel is painted, so only the background has to load.
pub(super) fn login_drawn(trace: &ScreenUiTrace) -> bool {
    trace.0.nodes.iter().any(|node| {
        node.id == "session.login.background"
            && node.components.image_asset_state.as_deref() == Some("Loaded")
    })
}

fn report_map(probe: &mut Probe) {
    let Some(timeline) = change_timeline::current() else {
        return;
    };
    for (name, at) in [
        ("enter", timeline.enter_ms),
        ("map_data", timeline.map_data_ms),
        ("tiles", timeline.tiles_ms),
        ("objects", timeline.objects_ms),
        ("minimap", timeline.minimap_ms),
        ("actors", timeline.actors_ms),
    ] {
        if let Some(at) = at {
            probe.line(format_args!("{name}\t{at:.1}"));
        }
    }
}

fn start_leg(probe: &mut Probe, leg: usize) {
    let target = (probe.home + Vec2::from(LEGS[leg])).max(Vec2::ZERO);
    let command = format!("walk {} {}", target.x, target.y);
    crate::CMDS.lock().unwrap().push(command);
    probe.enter(Phase::Walk(leg));
}
