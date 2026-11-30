//! Opt-in native client/server scenario. Login uses typed UI events; gameplay
//! also injects synthetic Bevy inputs through the production input systems.
//! This is not a claim about OS mouse or keyboard event delivery.

mod capture;
mod config;
mod driver;
mod input;

use std::time::Instant;

use bevy::prelude::*;

pub(super) use config::Config;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Login,
    Lobby,
    LobbyCaptured,
    Create,
    CreateCaptured,
    Game,
    GameCaptured,
    InventoryOpening,
    InventoryCaptured,
    InventoryClosing,
    Move,
    MovedCaptured,
    Finished,
}

impl Stage {
    fn label(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Lobby | Self::LobbyCaptured => "select",
            Self::Create | Self::CreateCaptured => "create",
            Self::Game | Self::GameCaptured => "game",
            Self::InventoryOpening | Self::InventoryCaptured | Self::InventoryClosing => {
                "inventory-input"
            }
            Self::Move | Self::MovedCaptured => "moved",
            Self::Finished => "finished",
        }
    }
}

#[derive(Clone, Debug)]
struct Position {
    map: String,
    x: u16,
    y: u16,
}

#[derive(Clone, Copy, Debug)]
struct WalkClick {
    cursor: Vec2,
    destination: Vec2,
}

#[derive(Resource)]
struct Scenario {
    config: Config,
    stage: Stage,
    entered_at: Instant,
    capture_pending: Option<&'static str>,
    capture_done: Option<&'static str>,
    failure: Option<String>,
    start: Option<Position>,
    finish: Option<Position>,
    route_attempt: usize,
    route_started_at: Instant,
    pending_click: Option<WalkClick>,
    input_sent: bool,
    ready_frames: u8,
    asset_wait: Vec<String>,
    asset_wait_reported: bool,
}

impl Scenario {
    fn new(config: Config) -> Self {
        Self {
            config,
            stage: Stage::Login,
            entered_at: Instant::now(),
            capture_pending: None,
            capture_done: None,
            failure: None,
            start: None,
            finish: None,
            route_attempt: 0,
            route_started_at: Instant::now(),
            pending_click: None,
            input_sent: false,
            ready_frames: 0,
            asset_wait: Vec::new(),
            asset_wait_reported: false,
        }
    }

    fn advance(&mut self, stage: Stage) {
        eprintln!(
            "native E2E stage: {} -> {}",
            self.stage.label(),
            stage.label()
        );
        self.stage = stage;
        self.entered_at = Instant::now();
        self.ready_frames = 0;
        self.input_sent = false;
        self.asset_wait.clear();
        self.asset_wait_reported = false;
    }

    fn capture_completed(&mut self, label: &'static str) -> bool {
        if self.capture_done == Some(label) {
            self.capture_done = None;
            self.capture_pending = None;
            true
        } else {
            false
        }
    }
}

pub(super) fn install(app: &mut App, config: Config) {
    eprintln!(
        "native E2E scenario enabled: phase={}, account={}, character={}, output={}",
        config.mode.label(),
        config.account,
        config.character,
        config.dir.display()
    );
    app.insert_resource(Scenario::new(config))
        .add_systems(PreUpdate, input::inject.after(bevy::input::InputSystems))
        .add_systems(
            PostUpdate,
            driver::drive.after(super::request_login_screenshot),
        );
}
