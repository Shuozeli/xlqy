//! Opt-in GPU screenshot of the native login screen for locked-screen QA.
//!
//! This captures Bevy's render target before macOS screen composition; it is
//! intentionally absent from normal gameplay unless the environment requests it.

mod scenario;

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::winit::WinitSettings;
use bevy_egui::EguiPostUpdateSet;

const PATH_ENV: &str = "XLQY_NATIVE_SCREENSHOT_PATH";
const READY_FRAMES: u8 = 3;
const WAIT_WARNING: Duration = Duration::from_secs(20);

#[derive(Resource)]
struct LoginScreenshotProbe {
    path: PathBuf,
    target: Option<Handle<Image>>,
    started_at: Instant,
    ready_frames: u8,
    requested: bool,
    warned: bool,
}

pub(super) fn install(app: &mut App) -> Result<bool, String> {
    let scenario = scenario::Config::from_env()?;
    let explicit_path = parse_path(std::env::var_os(PATH_ENV))?;
    if scenario.is_some() && explicit_path.is_some() {
        return Err(format!(
            "{PATH_ENV} and XLQY_NATIVE_E2E_DIR cannot be set together"
        ));
    }
    let Some(path) = explicit_path.or_else(|| scenario.as_ref().map(|run| run.login_path())) else {
        return Ok(false);
    };
    let parent = path
        .parent()
        .ok_or("screenshot path has no parent directory")?;
    if !parent.is_dir() {
        return Err(format!(
            "{PATH_ENV} parent directory does not exist: {}",
            parent.display()
        ));
    }
    if path.exists() {
        return Err(format!(
            "{PATH_ENV} would overwrite an existing file: {}",
            path.display()
        ));
    }
    app.insert_resource(WinitSettings::continuous())
        .insert_resource(LoginScreenshotProbe {
            path,
            target: None,
            started_at: Instant::now(),
            ready_frames: 0,
            requested: false,
            warned: false,
        })
        .add_systems(
            PostStartup,
            configure_offscreen_target
                .after(crate::runtime_config::world_compositing::CamerasReady),
        )
        .add_systems(
            PostUpdate,
            request_login_screenshot.after(EguiPostUpdateSet::PostProcessOutput),
        );
    if let Some(scenario) = scenario {
        scenario::install(app, scenario);
    }
    Ok(true)
}

fn configure_offscreen_target(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    cameras: Query<Entity, With<Camera2d>>,
    mut probe: ResMut<LoginScreenshotProbe>,
) {
    // The world camera and, on the source gamma path, the screen-UI camera
    // (the camera carrying bevy_egui's primary context) all move to one
    // offscreen target, so the login UI and Bevy world still compose on one
    // GPU image while the primary macOS window remains hidden behind the
    // lock screen.
    assert!(
        (1..=2).contains(&cameras.iter().count()),
        "native screenshot probe expects the world (and screen-UI) camera"
    );
    let target = images.add(Image::new_target_texture(
        800,
        600,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    for camera in &cameras {
        commands
            .entity(camera)
            .insert(RenderTarget::Image(target.clone().into()));
    }
    probe.target = Some(target);
}

fn parse_path(raw: Option<OsString>) -> Result<Option<PathBuf>, String> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        return Err(format!("{PATH_ENV} must be an absolute PNG path"));
    }
    if !path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
    {
        return Err(format!("{PATH_ENV} must end in .png"));
    }
    Ok(Some(path))
}

fn request_login_screenshot(
    mut commands: Commands,
    mut probe: ResMut<LoginScreenshotProbe>,
    session: Res<crate::SessionFlow>,
    trace: Res<crate::screen_ui::ScreenUiTrace>,
) {
    if probe.requested {
        return;
    }
    let login = session.0.screen == xlqy_app::SessionScreen::Login;
    let image_loaded = |id| {
        trace.0.nodes.iter().any(|node| {
            node.id == id && node.components.image_asset_state.as_deref() == Some("Loaded")
        })
    };
    let background_loaded = image_loaded("session.login.background");
    let panel_loaded = image_loaded("session.login.panel");
    probe.ready_frames = if login && background_loaded && panel_loaded {
        probe.ready_frames.saturating_add(1)
    } else {
        0
    };
    if probe.ready_frames >= READY_FRAMES {
        let Some(target) = probe.target.clone() else {
            eprintln!("native login screenshot has no offscreen render target");
            probe.requested = true;
            return;
        };
        probe.requested = true;
        eprintln!(
            "native login GPU screenshot requested: {}",
            probe.path.display()
        );
        commands
            .spawn(Screenshot::image(target))
            .observe(save_to_disk(probe.path.clone()));
    } else if !probe.warned && probe.started_at.elapsed() >= WAIT_WARNING {
        probe.warned = true;
        eprintln!(
            "native login screenshot still waiting: login={login}, background_loaded={background_loaded}, panel_loaded={panel_loaded}"
        );
    }
}

#[cfg(test)]
mod tests;
