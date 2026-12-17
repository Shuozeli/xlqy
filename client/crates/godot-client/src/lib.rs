//! Native Godot 4.7 GDExtension (`xlqy-godot`) for XLQY Android & Desktop.
#![recursion_limit = "512"]
//!
//! Shares 100% of `xlqy-core`, `xlqy-app`, `xlqy-wire` (`LOGIN_VERSION = 2`),
//! `xlqy-movement`, `engine-wire` (`xlqy.eng1`), `package_assets`, `corpse_peeling`,
//! `entity_interaction`, `action_dispatch`, `assistant`, the touch-UI command and snapshot layer
//! (`mobile_commands_impl`, `mobile_snapshot_impl`) without pulling in Bevy ECS, WebView, or WASM.

use std::collections::{HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use godot::builtin::{Array, GString, PackedByteArray, VarDictionary};
use godot::classes::{AudioStream, Font, FontFile, Image, ImageTexture, INode, Node, Node2D, Os};
use godot::obj::Gd;
use godot::prelude::*;
use xlqy_core::system_settings::prefs;
use serde_json::{json, Value};

use crate::package_assets::PackageRead;

pub mod ui {
    pub use xlqy_core::*;
}

pub mod clock {
    #[derive(Debug, Clone, Copy)]
    pub enum ClockCommand {}
}

pub mod runtime_config {
    pub mod page_flags {
        pub fn render_report_page() -> bool {
            false
        }
    }
}

// ── Shared Pure-Rust Client Modules (`client/src/...`) ───────────────────────
#[path = "../../../src/platform/package_assets/mod.rs"]
pub mod package_assets;
#[path = "../../../src/game_render/map/object_clock.rs"]
pub mod object_clock;
#[path = "../../../src/corpse_peeling/mod.rs"]
pub mod corpse_peeling;
#[path = "../../../src/entity_interaction.rs"]
pub mod entity_interaction_mod;
#[path = "../../../src/action_dispatch.rs"]
pub mod action_dispatch;
#[path = "../../../src/assistant/mod.rs"]
pub mod assistant;
#[path = "../../../src/platform/assistant_messages/mod.rs"]
pub mod assistant_messages;
#[path = "../../../src/platform/assistant_window/mod.rs"]
pub mod assistant_window;
#[path = "../../../src/platform/shop_windows/mod.rs"]
pub mod shop_windows;
#[path = "../../../src/platform/ranking/mod.rs"]
pub mod ranking_inbox;
#[path = "../../../src/platform/path_correlation/mod.rs"]
pub mod path_correlation;
#[path = "../../../src/runtime/asset_loading.rs"]
pub mod runtime_asset_loading_impl;
#[path = "../../../src/runtime/send_gate.rs"]
pub mod runtime_send_gate_impl;
#[path = "../../../src/runtime/latency/mod.rs"]
pub mod runtime_latency_impl;
#[path = "../../../src/runtime/inbox/mod.rs"]
pub mod runtime_inbox_impl;
#[path = "../../../src/screen_ui/hud/location/model.rs"]
mod hud_location_model_impl;
#[path = "../../../src/screen_ui/hud/location/projection.rs"]
mod hud_location_proj_impl;
#[path = "../../../src/screen_ui/hud/model.rs"]
pub mod hud_model_impl;
#[path = "../../../src/screen_ui/life_skill/auto_enhance_frame.rs"]
pub mod auto_enhance_frame_impl;
pub(crate) use hud_location_model_impl::{HudLocation, MinimapProjection};
pub(crate) use screen_ui::hud::location;
#[path = "../../../src/screen_ui/tasks/navigation.rs"]
pub mod tasks_nav_impl;
#[path = "../../../src/movement_sync/peer_manual_path/mod.rs"]
pub mod peer_manual_path_impl;
#[path = "../../../src/game_render/input/right_click/skill.rs"]
mod right_click;
mod assistant_commands;
mod assistant_file;
mod assistant_projection;
mod bag_shop_commands;
mod client_log;
mod craft_projection;
mod craft_sheet;
#[cfg(test)]
mod craft_tests;
#[cfg(test)]
mod gd_keys_tests;
mod daily_projection;
mod details_projection;
mod dialogue_projection;
mod guide;
mod hud_projection;
mod jump;
mod map_commands;
mod memory_reclaim;
mod phone_settings;
mod player_menu;
mod prompt_projection;
mod social_commands;
mod social_prompts;
mod world_click;
#[path = "../../../src/screen_ui/hud/status/countdown.rs"]
mod status_countdown_impl;
pub mod mobile_commands_impl;
pub mod mobile_snapshot_impl;

pub mod runtime {
    pub use crate::runtime_asset_loading_impl as asset_loading;
    pub use crate::runtime_inbox_impl as inbox;
    pub use crate::runtime_latency_impl as latency;
    pub use crate::runtime_send_gate_impl as send_gate;

    pub mod reconnect {
        use std::sync::Mutex;
        use std::time::Duration;
        use xlqy_app::{ResumeToken, SessionEffect, SessionEvent, SessionState, StoredLogin};

        static RECONNECT_DUE_AT: Mutex<Option<Duration>> = Mutex::new(None);

        pub(crate) fn receive_token(frame: &[u8]) -> bool {
            let Some(event) = xlqy_wire::resume_link::session_event_of_frame(frame) else {
                return false;
            };
            super::inbox::SESSION_INBOX.lock().unwrap().push(event);
            true
        }

        pub(crate) fn poll(now: Duration) -> Vec<SessionEvent> {
            let mut events = super::inbox::SESSION_INBOX
                .lock()
                .unwrap()
                .drain(..)
                .collect::<Vec<_>>();
            let mut due = RECONNECT_DUE_AT.lock().unwrap();
            if due.is_some_and(|at| now >= at) {
                *due = None;
                events.push(SessionEvent::ReconnectDue);
            }
            events
        }

        pub(crate) fn cancel_scheduled() {
            *RECONNECT_DUE_AT.lock().unwrap() = None;
        }

        pub(crate) fn observe_event(event: &SessionEvent) {
            if matches!(
                event,
                SessionEvent::BackToLogin
                    | SessionEvent::EnteredGame
                    | SessionEvent::LoginFailed(_)
                    | SessionEvent::Kicked(_)
                    | SessionEvent::LogoutTimedOut
            ) {
                cancel_scheduled();
            }
        }

        pub(crate) fn load_stored() -> Option<StoredLogin> {
            let raw = crate::net::read_stored_login_raw()?;
            StoredLogin::decode(&raw)
        }

        pub(crate) fn save_stored(login: &StoredLogin) {
            crate::net::write_stored_login_raw(Some(&login.encode()));
        }

        pub(crate) fn clear_stored() -> Option<ResumeToken> {
            let prev = load_stored().map(|l| l.token);
            crate::net::write_stored_login_raw(None);
            prev
        }

        pub(crate) fn revoke_token(token: &ResumeToken) {
            let frame = xlqy_wire::resume_link::encode_revoke(&token.0);
            let _ = crate::net::try_send_bytes(&frame);
        }

        pub(crate) fn apply(effect: SessionEffect, now: Duration) {
            match effect {
                SessionEffect::ScheduleReconnect(delay) => {
                    *RECONNECT_DUE_AT.lock().unwrap() = Some(now + delay);
                }
                SessionEffect::Announce(text) => {
                    crate::client_log::record(&format!("[session] {text}"));
                }
                SessionEffect::PersistLogin {
                    account,
                    character,
                    token,
                } => save_stored(&StoredLogin {
                    account,
                    character,
                    token,
                }),
                SessionEffect::ForgetLogin { token, revoke } => {
                    let stored = clear_stored();
                    if revoke {
                        for tok in token
                            .iter()
                            .chain(stored.iter().filter(|s| Some(*s) != token.as_ref()))
                        {
                            revoke_token(tok);
                        }
                    }
                }
                _ => {}
            }
        }

        pub(crate) fn start_remembered(session: &mut SessionState) {
            if let Some(login) = load_stored() {
                *session = login.session();
                if let SessionEffect::Connect {
                    account,
                    password,
                    resume_token,
                    ..
                } = session.remembered_login_connect()
                {
                    cancel_scheduled();
                    super::send_gate::close();
                    *super::inbox::FBS_WORLD.lock().unwrap() = None;
                    super::inbox::FBS_WORLD_REVISION
                        .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                    crate::net::connect(account, password, resume_token);
                }
                return;
            }
            if let Some(account) = crate::net::remembered_account() {
                session.account = account;
                session.remember_account = true;
            }
        }
    }
}

pub(crate) use entity_interaction_mod::{
    entity_interaction, pending_entity_action_valid, world_entity_interaction,
};
pub(crate) use runtime::inbox::*;
pub use runtime::send_gate as runtime_send_gate;

// ── Native Godot Submodules ──────────────────────────────────────────────────
pub mod apk_pack;
pub mod audio;
pub mod e2e_rpc;
#[path = "inbound.rs"]
pub mod platform_inbound;
pub mod net;
pub mod offline;
pub mod fireworks;
pub mod frame_cost;
pub mod screen_fade;
pub mod logic_update;
pub mod map_view;
#[cfg(target_os = "android")]
mod small_alloc;
pub mod tex_cache;
pub mod text_lines;
pub mod version_gate;
pub mod world_overlays;
pub mod world_scene;

static MONOTONIC_ORIGIN: LazyLock<Instant> = LazyLock::new(Instant::now);

pub fn monotonic_elapsed() -> Duration {
    MONOTONIC_ORIGIN.elapsed()
}

pub fn static_asset_url(path: &str) -> String {
    let trimmed = path.trim_start_matches('/');
    if trimmed.starts_with("assets/") {
        trimmed.to_owned()
    } else {
        format!("assets/{trimmed}")
    }
}

pub fn play_sound(url: &str) {
    audio::enqueue_sfx(url, 0.72);
}

pub fn runtime_latency_ping(send: &mut dyn FnMut(&[u8]) -> bool) {
    runtime::latency::send_due_ping(|payload| {
        if crate::net::try_send_bytes(payload).is_ok() {
            Ok(())
        } else {
            Err("not-open")
        }
    });
    let _ = send;
}

pub fn runtime_latency_pong(nonce: u32) {
    runtime::latency::receive_pong(nonce);
}

// ── Cast / Resource Preparation Lifecycle ────────────────────────────────────
pub mod preparation_lifecycle {
    #[derive(Clone, Default)]
    pub struct CastPreparation {
        pub active: Option<ActiveCastPreparation>,
    }

    #[derive(Clone)]
    pub struct ActiveCastPreparation {
        pub cast_id: String,
        pub skill_id: String,
        pub skill_name: String,
        pub actor_action: String,
        pub started_at_ms: u64,
        pub duration_ms: u32,
    }

    impl CastPreparation {
        pub fn tick_expire(&mut self, world: Option<&crate::ui::WorldSnapshot>, now_ms: u64) {
            let dead_or_out = world.is_none_or(|w| w.char.name.is_empty() || w.char.dead);
            if dead_or_out {
                self.active = None;
                return;
            }
            if self
                .active
                .as_ref()
                .is_some_and(|a| now_ms.saturating_sub(a.started_at_ms) >= u64::from(a.duration_ms))
            {
                self.active = None;
            }
        }
    }
}

pub use preparation_lifecycle::{ActiveCastPreparation, CastPreparation};

static PREP_INBOX: LazyLock<Mutex<Option<(String, String, u32)>>> =
    LazyLock::new(|| Mutex::new(None));

pub fn enqueue_resource_or_item_prep(outcome: &xlqy_wire::ActionOutcome, delay_seconds: u32) {
    if outcome.result == 1 && delay_seconds > 0 {
        let label = if outcome.ability.is_empty() {
            "采集".to_owned()
        } else {
            outcome.ability.clone()
        };
        *PREP_INBOX.lock().unwrap() = Some((
            label.clone(),
            label,
            delay_seconds.saturating_mul(1_000).min(15_000),
        ));
    }
}

// ── Screen UI Projections Shared with `snapshot.rs` & `commands.rs` ──────────
pub mod screen_ui {
    pub mod dialogue {
        pub mod assets {
            include!(concat!(env!("OUT_DIR"), "/dialogue_registry.rs"));

            /// `registry` is sorted by its lower-case source paths.
            pub(crate) fn portrait_in(registry: &[(&str, &str)], path: &str) -> Option<String> {
                let normalized = path
                    .trim()
                    .trim_start_matches(['/', '\\'])
                    .replace('\\', "/")
                    .to_lowercase();
                registry
                    .binary_search_by_key(&normalized.as_str(), |(p, _)| *p)
                    .ok()
                    .map(|idx| crate::static_asset_url(registry[idx].1))
            }
        }

        #[derive(Default)]
        pub struct DialogueState {
            identity: String,
            response_pending: bool,
            pub page: usize,
            pub selected: usize,
            pub scroll: usize,
            pub input: String,
        }

        impl DialogueState {
            pub fn sync(&mut self, convo: &xlqy_core::Convo) {
                let identity = format!("{}:{}", convo.interaction_id, convo.node_id);
                if self.identity != identity {
                    self.identity = identity;
                    self.response_pending = false;
                    self.page = 0;
                    self.selected = 0;
                    self.scroll = 0;
                    self.input.clear();
                }
                self.selected = self.selected.min(convo.choices.len().saturating_sub(1));
            }

            pub fn advance(&mut self, convo: &xlqy_core::Convo) -> bool {
                self.sync(convo);
                if self.page + 1 < convo.presentation.pages.len() {
                    self.page += 1;
                    false
                } else {
                    convo.requires_response
                }
            }

            pub fn claim_response(&mut self, convo: &xlqy_core::Convo) -> bool {
                self.sync(convo);
                if !convo.requires_response || self.response_pending {
                    return false;
                }
                self.response_pending = true;
                true
            }

            pub fn response_pending(&self) -> bool {
                self.response_pending
            }
        }
    }

    pub mod hud {
        pub mod location {
            pub(crate) use crate::hud_location_model_impl::{HudLocation, MinimapProjection};
            pub(crate) use crate::hud_location_proj_impl::project;
        }

        pub use crate::hud_model_impl as model;
    }

    pub mod tasks {
        pub use crate::tasks_nav_impl as navigation;
    }
}

// ── Movement, Walker, MapGrid, & Peer Motion Glue ────────────────────────────
#[derive(Default)]
pub struct RemoteMotions(pub xlqy_core::remote_presentation::RemotePresentation);

#[derive(Default)]
pub struct ServerTimeline(pub xlqy_core::ServerTimelineAnchor);

pub mod movement_sync {
    use std::collections::HashSet;
    use std::ops::{Deref, DerefMut};

    use glam::Vec2;
    use xlqy_core::navigation::source_path::{
        ObstacleClass, SourceObstacleGrid, SourceOccupancy, CELL_HEIGHT, CELL_WIDTH,
    };
    use xlqy_core::{MapSceneObject, PathResponse, WorldSnapshot};
    use xlqy_movement::{MoveCommand, NavGrid, Outbox, RouteWorld, RunContext};

    pub use xlqy_core::navigation::pending_action_in_range;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct WorldView {
        zoom: f32,
    }

    impl Default for WorldView {
        fn default() -> Self {
            Self { zoom: 1.0 }
        }
    }

    impl WorldView {
        pub fn with_zoom(zoom: f32) -> Self {
            Self {
                zoom: zoom.clamp(0.5, 2.0),
            }
        }

        pub fn zoom(self) -> f32 {
            self.zoom
        }
    }

    pub struct Walker {
        pub motion: xlqy_movement::Walker,
        pub chase_seen_seq: Option<u64>,
        pub smooth_camera: Vec2,
        pub smooth_camera_ready: bool,
        pub camera: Vec2,
        pub view: WorldView,
        pub camera_focus: Vec2,
        pub camera_speed: f32,
        pub requested_jump: Option<Vec2>,
    }

    impl Default for Walker {
        fn default() -> Self {
            Self {
                motion: xlqy_movement::Walker::default(),
                chase_seen_seq: None,
                smooth_camera: Vec2::ZERO,
                smooth_camera_ready: false,
                camera: Vec2::ZERO,
                view: WorldView::default(),
                camera_focus: Vec2::ZERO,
                camera_speed: 2.0,
                requested_jump: None,
            }
        }
    }

    impl Deref for Walker {
        type Target = xlqy_movement::Walker;
        fn deref(&self) -> &Self::Target {
            &self.motion
        }
    }

    impl DerefMut for Walker {
        fn deref_mut(&mut self) -> &mut Self::Target {
            &mut self.motion
        }
    }

    impl Walker {
        pub fn display_camera(&self) -> Vec2 {
            if self.smooth_camera_ready {
                self.smooth_camera
            } else {
                self.camera
            }
        }
    }

    #[derive(Default)]
    pub struct MapGrid {
        pub loaded_for: String,
        pub cell_w: f32,
        pub cell_h: f32,
        pub blocked: HashSet<(i32, i32)>,
        pub fetching: bool,
        pub img: String,
        pub world_w: f32,
        pub world_h: f32,
        pub tile_cols: u32,
        pub tile_rows: u32,
        pub tile_names: Vec<String>,
        pub tile_indices: Vec<u16>,
        pub tile_base: String,
        pub obj_ground: Vec<MapSceneObject>,
        pub obj_scene: Vec<MapSceneObject>,
        pub npc_placements: Vec<xlqy_core::MapNpcPlacement>,
        pub obstacles: Option<SourceObstacleGrid>,
    }

    impl MapGrid {
        pub fn begin_fetch(&mut self, map: &str) -> bool {
            if map.is_empty() || self.loaded_for == map || self.fetching {
                return false;
            }
            *self = Self {
                fetching: true,
                ..Default::default()
            };
            true
        }

        pub fn apply_resource(&mut self, v: xlqy_core::MapResource, url: impl Fn(&str) -> String) {
            self.cell_w = v.cell_width.max(1.0);
            self.cell_h = v.cell_height.max(1.0);
            self.loaded_for = v.map;
            self.img = url(&v.image);
            self.world_w = v.world_width as f32;
            self.world_h = v.world_height as f32;
            self.tile_cols = v.tile_columns;
            self.tile_rows = v.tile_rows;
            self.tile_base = url(&v.tile_base);
            self.tile_names = v.tile_names;
            self.tile_indices = v.tile_indices;
            self.obj_ground = v.ground_objects;
            self.obj_scene = v.scene_objects;
            self.npc_placements = v.npc_placements;
            self.blocked = v.blocked.into_iter().map(|c| (c.x, c.y)).collect();
            self.obstacles = v.obstacles;
            self.fetching = false;
        }

        pub fn is_blocked(&self, wx: f32, wy: f32) -> bool {
            if self.cell_w <= 0.0 {
                return false;
            }
            let c = (
                (wx / self.cell_w).floor() as i32,
                (wy / self.cell_h).floor() as i32,
            );
            self.blocked.contains(&c)
        }

        /// Source `GetObst`, as the desktop's grid answers it: outside the map
        /// is an obstacle; before the map has loaded, only the server can tell.
        pub fn obstacle_class(&self, x: i32, y: i32) -> ObstacleClass {
            let Some(grid) = &self.obstacles else {
                return ObstacleClass::Passable;
            };
            let col = x.div_euclid(i32::from(CELL_WIDTH)) as isize;
            let row = y.div_euclid(i32::from(CELL_HEIGHT)) as isize;
            grid.cell(col, row).unwrap_or(ObstacleClass::MapObstacle)
        }

        pub fn tile_name(&self, row: u32, column: u32) -> Option<&str> {
            let flat = row.checked_mul(self.tile_cols)?.checked_add(column)?;
            let encoded = *self.tile_indices.get(flat as usize)?;
            encoded
                .checked_sub(1)
                .and_then(|idx| self.tile_names.get(idx as usize))
                .map(String::as_str)
        }
    }

    impl NavGrid for MapGrid {
        fn loaded_for(&self) -> &str {
            &self.loaded_for
        }
        fn obstacles(&self) -> Option<&SourceObstacleGrid> {
            self.obstacles.as_ref()
        }
        fn cell_size(&self) -> (f32, f32) {
            (self.cell_w, self.cell_h)
        }
        fn is_blocked(&self, x: f32, y: f32) -> bool {
            MapGrid::is_blocked(self, x, y)
        }
    }

    pub struct StoreWorld;

    impl RouteWorld for StoreWorld {
        fn mounted(&self) -> bool {
            crate::FBS_WORLD
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|w| w.char.mount)
        }

        fn occupancy(&self) -> SourceOccupancy {
            crate::FBS_WORLD
                .lock()
                .unwrap()
                .as_ref()
                .map(xlqy_movement::world_occupancy)
                .unwrap_or_default()
        }
    }

    pub fn local_run_speed(world: Option<&WorldSnapshot>) -> u8 {
        world.map_or(8, |w| w.char.speed.clamp(1, 32) as u8)
    }

    pub fn current_run_speed() -> u8 {
        local_run_speed(crate::FBS_WORLD.lock().unwrap().as_ref())
    }

    pub fn run_context() -> RunContext {
        let world = crate::FBS_WORLD.lock().unwrap();
        RunContext {
            speed: local_run_speed(world.as_ref()),
            mounted: world.as_ref().is_some_and(|w| w.char.mount),
        }
    }

    pub fn send(out: Outbox, mut act: impl FnMut(&str, &str, u64)) {
        for command in out {
            match command {
                MoveCommand::Act {
                    action,
                    argument,
                    index,
                } => act(&action, &argument, index),
                packet => send_packet(packet),
            }
        }
    }

    pub fn send_packets(out: Outbox) {
        for command in out {
            send_packet(command);
        }
    }

    fn send_packet(command: MoveCommand) {
        match command {
            MoveCommand::Run {
                x,
                y,
                dest_x,
                dest_y,
                speed,
            } => crate::net::send_run(x, y, dest_x, dest_y, speed),
            MoveCommand::Move { x, y } => crate::net::send_move(x, y),
            MoveCommand::Stand { x, y, direction } => crate::net::send_stand(x, y, direction),
            MoveCommand::RequestPath {
                map,
                start,
                end,
                mounted,
            } => crate::net::fetch_path(&map, start, end, mounted),
            MoveCommand::Act { .. } => {}
        }
    }

    pub fn request_walk_path(walker: &mut Walker, destination: Vec2) {
        let mut out = Vec::new();
        xlqy_movement::request_walk_path(walker, destination, run_context(), &mut out);
        send_packets(out);
    }

    pub fn defer_local_run_destination(walker: &mut Walker, destination: Vec2) -> bool {
        xlqy_movement::defer_local_run_destination(walker, destination)
    }

    pub fn stop_for_action(walker: &mut Walker) {
        let mut out = Vec::new();
        xlqy_movement::stop_for_action(walker, &mut out);
        send_packets(out);
    }

    pub fn stand_in_place(walker: &mut Walker) -> (u16, u16, u8) {
        let mut out = Vec::new();
        let res = xlqy_movement::stand_in_place(walker, &mut out);
        send_packets(out);
        res
    }

    pub fn interact_or_request_approach(
        walker: &mut Walker,
        actions: &mut crate::Actions,
        action: &str,
        target_id: &str,
        target: Vec2,
    ) {
        let mut out = Vec::new();
        xlqy_movement::interact_or_request_approach(
            walker,
            action,
            target_id,
            target,
            run_context(),
            &mut out,
        );
        send(out, |a, arg, idx| actions.push(a, arg, idx));
    }

    pub fn apply_move_result(walker: &mut Walker, point: (u16, u16), accepted: bool) {
        let mut out = Vec::new();
        xlqy_movement::apply_move_result(walker, point, accepted, &mut out);
        send_packets(out);
    }

    pub fn apply_path_reply(walker: &mut Walker, grid: &MapGrid, reply: &PathResponse) -> bool {
        let mounted = StoreWorld.mounted();
        xlqy_movement::apply_path_reply(walker, grid, reply, mounted)
    }

    pub fn source_direction_vector(direction: u8) -> Vec2 {
        match direction % 8 {
            0 => Vec2::new(0.0, 1.0),
            1 => Vec2::new(-1.0, 1.0).normalize(),
            2 => Vec2::new(-1.0, 0.0),
            3 => Vec2::new(-1.0, -1.0).normalize(),
            4 => Vec2::new(0.0, -1.0),
            5 => Vec2::new(1.0, -1.0).normalize(),
            6 => Vec2::new(1.0, 0.0),
            _ => Vec2::new(1.0, 1.0).normalize(),
        }
    }

    pub use crate::peer_manual_path_impl as peer_manual_path;
}

pub use movement_sync::{
    defer_local_run_destination, interact_or_request_approach, request_walk_path, MapGrid, Walker,
};

pub fn peer_manual_run_event(
    world: &ui::WorldSnapshot,
    actor_id: &str,
    destination: ui::MapCoord,
    speed: u8,
) -> Option<movement_sync::peer_manual_path::PeerManualEvent> {
    movement_sync::peer_manual_path::run_event(world, actor_id, destination, speed)
}

pub fn peer_manual_stand_event(
    world: &ui::WorldSnapshot,
    actor_id: &str,
    position: ui::MapCoord,
) -> Option<movement_sync::peer_manual_path::PeerManualEvent> {
    movement_sync::peer_manual_path::stand_event(world, actor_id, position)
}

// ── Outbound Action Queue (`Actions`) ────────────────────────────────────────
enum QueuedAction {
    Routed(String, String, u64),
    Typed(xlqy_app::ClientCommand),
    NavigateTaskNpc(usize),
    NavigateNpc { name: String, x: i32, y: i32 },
    AppearanceAction(u8),
}

#[derive(Default)]
pub struct Actions(Vec<QueuedAction>);

impl Actions {
    pub fn push(&mut self, a: &str, arg: &str, idx: u64) {
        self.0.push(QueuedAction::Routed(a.into(), arg.into(), idx));
    }

    pub fn push_typed(&mut self, command: xlqy_app::ClientCommand) {
        self.0.push(QueuedAction::Typed(command));
    }

    pub fn push_task_navigation(&mut self, query_index: usize) {
        self.0.push(QueuedAction::NavigateTaskNpc(query_index));
    }

    pub fn push_npc_navigation(&mut self, name: String, x: i32, y: i32) {
        self.0.push(QueuedAction::NavigateNpc { name, x, y });
    }

    pub fn push_appearance_action(&mut self, appearance_action: u8) {
        self.0
            .push(QueuedAction::AppearanceAction(appearance_action));
    }

    pub fn push_disengage(&mut self) {
        self.push_appearance_action(0);
    }
}

// ── Shared Mobile Command Dispatcher & Snapshot Projector ────────────────────
pub mod mobile_bridge {
    pub use crate::mobile_commands_impl as commands;
    pub use crate::mobile_snapshot_impl as snapshot;
    pub use crate::version_gate;
}

static CMD_QUEUE: LazyLock<Mutex<Vec<mobile_bridge::commands::MobileCmd>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
static ACTIVE_SHEET: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new("none".to_owned()));

pub static SNAPSHOT_REV: AtomicU64 = AtomicU64::new(0);
static LAST_DELTA_JSON: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new("{}".to_owned()));
static FULL_SNAPSHOT_JSON: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new("{}".to_owned()));
pub static HUD_LAYOUT_JSON: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new("{}".to_owned()));
static BACK_REQUESTED: AtomicBool = AtomicBool::new(false);
static CLOSE_REQUESTED: AtomicBool = AtomicBool::new(false);

pub fn enqueue_mobile_cmd(verb: String, arg: String, a: i32, b: i32) {
    if verb == "joystick" {
        let active = arg != "0" && (a.abs() > 10 || b.abs() > 10);
        let mapped = if active { "stick" } else { "stick_stop" };
        CMD_QUEUE.lock().unwrap().push(mobile_bridge::commands::MobileCmd {
            verb: mapped.to_owned(),
            arg: String::new(),
            a,
            b,
        });
        return;
    }
    if verb == "active_sheet" {
        *ACTIVE_SHEET.lock().unwrap() = arg;
        return;
    }
    CMD_QUEUE
        .lock()
        .unwrap()
        .push(mobile_bridge::commands::MobileCmd { verb, arg, a, b });
}

pub fn enqueue_console_cmd(cmd: String) {
    CMDS.lock().unwrap().push(cmd);
}

pub fn full_snapshot_json() -> String {
    FULL_SNAPSHOT_JSON.lock().unwrap().clone()
}

pub fn trigger_back_request() -> bool {
    BACK_REQUESTED.store(true, Ordering::Release);
    true
}

static EMPTY_WORLD: LazyLock<ui::WorldSnapshot> = LazyLock::new(Default::default);

fn edit_config(edit: impl FnOnce(&mut xlqy_wire::AssistantConfigEditor)) {
    edit(&mut ASSISTANT_SERVER_VIEW.lock().unwrap().config_editor);
}

pub fn apply_ui_event(model: &mut ui::UiModel, event: ui::UiEvent, actions: &mut Actions) {
    let outgoing = if let Ok(mut world) = FBS_WORLD.lock() {
        let world = world.get_or_insert_with(Default::default);
        let out = ui::dispatch_with_world(model, event, world);
        FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
        out
    } else {
        ui::reduce(model, event)
    };
    for action in outgoing {
        match action {
            ui::ServerAction::AssistantStatistics(act) => assistant::statistics::dispatch(act),
            ui::ServerAction::AssistantWindow(cmd) => assistant_window::dispatch(cmd, model),
            ui::ServerAction::AssistantMedicine(edit) => ASSISTANT_SERVER_VIEW
                .lock()
                .unwrap()
                .config_editor
                .edit_medicine(edit),
            ui::ServerAction::AssistantProtection(edit) => ASSISTANT_SERVER_VIEW
                .lock()
                .unwrap()
                .config_editor
                .edit_protection(edit),
            ui::ServerAction::AssistantChat(edit) => edit_config(|e| e.edit_chat(edit)),
            ui::ServerAction::AssistantBasic(edit) => edit_config(|e| e.edit_basic(edit)),
            ui::ServerAction::AssistantFilters(cmd) => edit_config(|e| e.edit_filters(cmd)),
            ui::ServerAction::AssistantSkill(edit) => edit_config(|e| e.edit_skill(edit)),
            ui::ServerAction::AssistantActivityEnabled { kind, enabled } => {
                let mut server = ASSISTANT_SERVER_VIEW.lock().unwrap();
                if server.config_editor.editable() && kind <= 4 {
                    server.config_editor.set_activity_enabled(kind, enabled);
                }
            }
            ui::ServerAction::Act { verb, arg, idx } => actions.push(&verb, &arg, idx),
            ui::ServerAction::Sit => {
                let alive = FBS_WORLD
                    .lock()
                    .ok()
                    .and_then(|w| w.as_ref().map(|w| !w.char.dead))
                    .unwrap_or(false);
                if alive {
                    *PENDING_ANIM.lock().unwrap() = Some(PendingActorAction {
                        action: "打坐".into(),
                        direction: None,
                    });
                }
                if let Ok(cmd) = xlqy_app::ClientCommand::try_from(ui::ServerAction::Sit) {
                    actions.push_typed(cmd);
                }
            }
            action @ (ui::ServerAction::Trade(_)
            | ui::ServerAction::AssistantLearning(_)
            | ui::ServerAction::AssistantExchange(_)
            | ui::ServerAction::Chat { .. }
            | ui::ServerAction::Craft { .. }
            | ui::ServerAction::CraftPrompt { .. }
            | ui::ServerAction::MoveItem { .. }
            | ui::ServerAction::TransferStoreGold { .. }
            | ui::ServerAction::OpenCashShopMenu
            | ui::ServerAction::OpenAssistantShop(_)
            | ui::ServerAction::RequestRanking(_)
            | ui::ServerAction::RequestPlayerLog(_)
            | ui::ServerAction::Afk(_)
            | ui::ServerAction::Welfare(_)
            | ui::ServerAction::Mailbox(_)
            | ui::ServerAction::BuyItem { .. }
            | ui::ServerAction::SellItem { .. }
            | ui::ServerAction::InventoryItem { .. }
            | ui::ServerAction::ItemService { .. }
            | ui::ServerAction::Vending { .. }
            | ui::ServerAction::BuyVendingItem { .. }
            | ui::ServerAction::EquipmentUpgrade(_)
            | ui::ServerAction::EquipmentRefine(_)
            | ui::ServerAction::EquipmentInlay(_)
            | ui::ServerAction::EquipmentRecycle(_)
            | ui::ServerAction::SetPkMode(_)) => {
                if let Ok(cmd) = xlqy_app::ClientCommand::try_from(action) {
                    actions.push_typed(cmd);
                }
            }
            action @ (ui::ServerAction::Quit
            | ui::ServerAction::ReturnToLogin
            | ui::ServerAction::TrustManage) => {
                let kind = match action {
                    ui::ServerAction::Quit => xlqy_app::LogoutKind::Quit,
                    ui::ServerAction::ReturnToLogin => xlqy_app::LogoutKind::ReturnToLogin,
                    _ => xlqy_app::LogoutKind::OfflineTrust,
                };
                if let Ok(cmd) = xlqy_app::ClientCommand::try_from(action) {
                    actions.push_typed(cmd);
                    SESSION_INBOX
                        .lock()
                        .unwrap()
                        .push(xlqy_app::SessionEvent::LogoutRequested(kind));
                }
            }
            ui::ServerAction::NavigateTaskNpc { query_index } => {
                actions.push_task_navigation(query_index);
            }
            ui::ServerAction::NavigateNpc { name, x, y } => {
                actions.push_npc_navigation(name, x, y);
            }
            ui::ServerAction::SetLocale(locale) => {
                net::remember_locale(locale);
                net::send_set_locale(locale);
            }
            ui::ServerAction::ToggleMount => {
                let mounted = FBS_WORLD
                    .lock()
                    .ok()
                    .and_then(|w| w.as_ref().map(|w| w.char.mount))
                    .unwrap_or(false);
                actions.push_typed(xlqy_app::ClientCommand::SetMount { mounted: !mounted });
            }
            ui::ServerAction::AppearanceAction(act) => actions.push_appearance_action(act),
        }
    }
}

// ── Stateful Native GameCore ─────────────────────────────────────────────────
struct GameCore {
    session: xlqy_app::SessionState,
    model: ui::UiModel,
    walker: Walker,
    grid: MapGrid,
    actions: Actions,
    remote_motions: RemoteMotions,
    server_timeline: ServerTimeline,
    preparation: CastPreparation,
    dialogue_state: screen_ui::dialogue::DialogueState,
    mobile_runtime: mobile_bridge::commands::MobileRuntimeState,
    craft_sheet: craft_sheet::CraftSheet,
    section_cache: mobile_bridge::snapshot::SectionCache,
    world_render: world_scene::WorldRenderState,
    audio_ctrl: audio::NativeAudioController,
    cached_world: Arc<ui::WorldSnapshot>,
    cached_world_rev: u64,
    pinch_zoom: Option<f32>,
    last_settings_zoom: f32,
    /// 系统设置 as last read or written on this device.
    saved_prefs: Option<prefs::Prefs>,
    remote_positions: Vec<xlqy_core::RemoteMotionPoint>,
    remote_poses: Vec<(i64, u8, i64)>,
    remote_lifts: Vec<i32>,
    logout_deadline: Option<Duration>,
    remembered_checked: bool,
    /// 联网版 / 单机版, chosen on the login screen (`offline`).
    play_mode: xlqy_app::PlayMode,
    /// The local server port the socket points at (单机版).
    offline_port_applied: Option<u16>,
    files_dir: Option<PathBuf>,
    offline_store: Option<Arc<apk_pack::NativeAssetStore>>,
    trade_was_active: bool,
    ui_rev: u64,
    /// What the assistant's NPC list was last built from.
    observed_map: Option<(String, String, usize, bool)>,
    last_snapshot_ms: u64,
    elapsed_sec: f64,
    last_pub_in_game: Option<bool>,
    last_pub_conn: String,
    last_pregame_session: Value,
    last_mount_sent_ms: Option<u64>,
    pending_mount_target: Option<(u64, bool)>,
}

impl Default for GameCore {
    fn default() -> Self {
        // Every kill shows its experience in the phone log, not only 1000+.
        ui::action_feedback::set_exp_line_minimum(1);
        let session = xlqy_app::SessionState::default();
        let model = ui::UiModel::default();
        let last_settings_zoom = model.settings.world_zoom.factor();
        Self {
            session,
            model,
            walker: Walker::default(),
            grid: MapGrid::default(),
            actions: Actions::default(),
            remote_motions: RemoteMotions::default(),
            server_timeline: ServerTimeline::default(),
            preparation: CastPreparation::default(),
            dialogue_state: screen_ui::dialogue::DialogueState::default(),
            mobile_runtime: mobile_bridge::commands::MobileRuntimeState::default(),
            craft_sheet: Default::default(),
            section_cache: mobile_bridge::snapshot::SectionCache::default(),
            world_render: world_scene::WorldRenderState::default(),
            audio_ctrl: audio::NativeAudioController::default(),
            cached_world: Arc::new(ui::WorldSnapshot::default()),
            cached_world_rev: 0,
            pinch_zoom: None,
            last_settings_zoom,
            saved_prefs: None,
            remote_positions: Vec::new(),
            remote_poses: Vec::new(),
            remote_lifts: Vec::new(),
            logout_deadline: None,
            remembered_checked: false,
            play_mode: xlqy_app::PlayMode::Online,
            offline_port_applied: None,
            files_dir: None,
            offline_store: None,
            trade_was_active: false,
            ui_rev: 1,
            observed_map: None,
            last_snapshot_ms: 0,
            elapsed_sec: 0.0,
            last_pub_in_game: None,
            last_pub_conn: String::new(),
            last_pregame_session: Value::Null,
            last_mount_sent_ms: None,
            pending_mount_target: None,
        }
    }
}

impl GameCore {
    /// Read this device's 系统设置 once the files directory is known.
    fn load_settings(&mut self) {
        if let Some(raw) = net::load_options() {
            prefs::apply(&mut self.model, prefs::decode(&raw));
        }
        self.saved_prefs = Some(prefs::current(&self.model));
    }

    /// Write 系统设置 after a change.
    fn save_changed_settings(&mut self) {
        let current = prefs::current(&self.model);
        if self.saved_prefs.as_ref().is_some_and(|saved| *saved != current) {
            net::save_options(&prefs::encode(&current));
            self.saved_prefs = Some(current);
        }
    }

    /// Keep the session and the socket in step with the 单机版 server.
    /// Returns whether a login may go ahead (always in the 联网版).
    fn step_offline(&mut self) -> bool {
        if !offline::available() {
            return true;
        }
        self.session.play_mode = Some(self.play_mode);
        if self.play_mode != xlqy_app::PlayMode::Offline {
            return true;
        }
        if offline::take_retry_request() {
            offline::stop(Duration::from_secs(20));
        }
        let view = offline::view();
        if view.phase == offline::Phase::Off {
            self.start_offline();
        }
        match offline::ready_port() {
            Some(port) => {
                if self.offline_port_applied != Some(port) {
                    self.offline_port_applied = Some(port);
                    net::use_local_server(Some(port));
                    version_gate::settle_offline();
                    if self.session.screen == xlqy_app::SessionScreen::Login {
                        self.session.status.clear();
                    }
                    self.ui_rev = self.ui_rev.wrapping_add(1);
                }
                true
            }
            None => {
                if self.offline_port_applied.take().is_some() {
                    net::use_local_server(None);
                    net::use_offline_preferences(true);
                }
                false
            }
        }
    }

    fn start_offline(&mut self) {
        let (Some(files_dir), Some(store)) = (self.files_dir.clone(), self.offline_store.clone())
        else {
            return;
        };
        offline::start(files_dir, store, logic_update::running_seq());
    }

    /// The login screen's 联网版/单机版 switch (`SessionEffect::SwitchPlayMode`).
    fn switch_play_mode(&mut self, target: xlqy_app::PlayMode) {
        if !offline::available() || target == self.play_mode {
            return;
        }
        offline::save_play_mode(self.files_dir.as_deref(), target);
        self.play_mode = target;
        self.session.play_mode = Some(target);
        runtime::reconnect::cancel_scheduled();
        runtime::send_gate::close();
        self.offline_port_applied = None;
        match target {
            xlqy_app::PlayMode::Offline => {
                net::disconnect();
                net::use_offline_preferences(true);
                version_gate::settle_offline();
                self.start_offline();
            }
            xlqy_app::PlayMode::Online => {
                net::use_local_server(None);
                // The client's socket is closed: its disconnect save is part
                // of the stop, which may take a moment.
                let _ = std::thread::Builder::new()
                    .name("xlqy-solo-stop".into())
                    .spawn(|| offline::stop(Duration::from_secs(20)));
                version_gate::configure(
                    net::ws_url_string(),
                    version_gate::current_release(),
                    None,
                );
                version_gate::start_probe();
                self.session.status.clear();
            }
        }
        // Each mode remembers its own account.
        let account = net::remembered_account();
        self.session.remember_account = account.is_some();
        self.session.account = account.unwrap_or_default();
        self.session.password.clear();
        self.remembered_checked = false;
        self.ui_rev = self.ui_rev.wrapping_add(1);
    }

    fn sync_cached_world(&mut self) -> Arc<ui::WorldSnapshot> {
        let rev = FBS_WORLD_REVISION.load(Ordering::Acquire);
        if self.cached_world_rev != rev || rev == 0 {
            let guard = FBS_WORLD.lock().unwrap();
            if let Some(w) = guard.as_ref() {
                self.cached_world = frame_cost::timed("tick.world_copy", || Arc::new(w.clone()));
                self.cached_world_rev = rev.max(1);
            } else {
                self.cached_world = Arc::new(ui::WorldSnapshot::default());
                self.cached_world_rev = 0;
            }
        }
        Arc::clone(&self.cached_world)
    }

    fn tick(&mut self, delta: f32) {
        let dt = delta.clamp(0.0, 0.25);
        self.elapsed_sec += f64::from(dt);
        let now_dur = monotonic_elapsed();
        let now_ms = (now_dur.as_secs_f64() * 1_000.0).round().max(0.0) as u64;

        // 0. 单机版: follow the local server; the login waits for it.
        let offline_ready = self.step_offline();
        // Auto-resume stored login ONCE after version_gate passes (`STATE_OK`)
        let v_state = version_gate::current_state().0;
        if !self.remembered_checked && v_state != version_gate::STATE_CHECKING && offline_ready {
            self.remembered_checked = true;
            if v_state == version_gate::STATE_OK
                && self.session.screen == xlqy_app::SessionScreen::Login
                && !self.session.is_login_connecting()
            {
                runtime::reconnect::start_remembered(&mut self.session);
            }
        }

        // 1. Drain Mobile UI Commands & Console Commands
        let cmds: Vec<_> = CMD_QUEUE.lock().unwrap().drain(..).collect();
        let in_game = self.session.in_game_world();
        let had_cmds =
            !cmds.is_empty() || self.mobile_runtime.queued_quick_skill.is_some() || in_game;
        let mut session_events = Vec::new();
        let mut ui_events = Vec::new();
        if !cmds.is_empty() || in_game {
            if cmds.iter().any(|c| c.verb == "set_zoom") {
                self.pinch_zoom = None;
            }
            let world_arc = self.sync_cached_world();
            mobile_bridge::commands::execute_commands(
                cmds.clone(),
                &mut self.mobile_runtime,
                in_game,
                self.elapsed_sec,
                &mut session_events,
                &world_arc,
                &mut self.model,
                &mut self.walker,
                &self.grid,
                &mut self.actions,
                &mut ui_events,
                &mut self.dialogue_state,
            );
            // The held joystick says where to seven times a second; that
            // changes no window.
            if cmds.iter().any(|c| !matches!(c.verb.as_str(), "stick" | "stick_stop")) {
                self.ui_rev = self.ui_rev.wrapping_add(1);
            }
        }
        let had_user_cmds = !cmds.is_empty();
        for sev in session_events {
            SESSION_INBOX.lock().unwrap().push(sev);
        }

        self.drain_console_commands(now_ms);

        // 2. Session State Machine & Reconnect
        self.step_session(now_dur);

        // 3. Drain S2C Motion / Move / Path / Map Inboxes
        self.step_world_inboxes(now_ms);

        // 4. UI Model Reduction (`ui_events` + `UI_INBOX` + screen window inboxes)
        self.step_ui_state(ui_events, now_ms);

        // 5. Local Walker A* & Camera Smoothing
        self.step_walker_and_camera(dt, now_ms);

        // 6. Flush Outbound Actions over Native WebSocket
        self.flush_actions(now_ms);

        // 7. Update World Render VFX / Floaters & Remote Actor Positions
        let sound_on = self.model.system_options[ui::SystemOption::Sound.index()];
        {
            let mut guard = FBS_WORLD.lock().unwrap();
            let prep_in = PREP_INBOX.lock().unwrap().take();
            if let Some((skill_name, actor_action, duration_ms)) = prep_in {
                self.preparation.active = Some(ActiveCastPreparation {
                    cast_id: format!("prep-{now_ms}"),
                    skill_id: String::new(),
                    skill_name,
                    actor_action,
                    started_at_ms: now_ms,
                    duration_ms,
                });
            }
            self.preparation.tick_expire(guard.as_ref(), now_ms);

            if let Some(world) = guard.as_mut() {
                let base_map = world.char.map.split('@').next().unwrap_or(&world.char.map);
                if !base_map.is_empty() && self.grid.begin_fetch(base_map) {
                    net::fetch_map(base_map);
                }
                let orig_poses: Vec<_> = world
                    .entities
                    .iter()
                    .map(|e| (e.direction, e.appearance_action, e.state))
                    .collect();
                self.remote_positions =
                    self.remote_motions
                        .0
                        .project(&world.char.map, &mut world.entities, now_ms);
                self.remote_poses = world
                    .entities
                    .iter()
                    .map(|e| (e.direction, e.appearance_action, e.state))
                    .collect();
                self.remote_lifts = world
                    .entities
                    .iter()
                    .map(|e| self.remote_motions.0.jump_lift(&e.id, now_ms))
                    .collect();
                for (ent, (dir, app, st)) in world.entities.iter_mut().zip(orig_poses) {
                    ent.direction = dir;
                    ent.appearance_action = app;
                    ent.state = st;
                }
            } else {
                self.remote_positions.clear();
                self.remote_poses.clear();
                self.remote_lifts.clear();
            }
        }
        {
            let world_arc = self.sync_cached_world();
            if !world_arc.char.name.is_empty() {
                self.world_render.ingest_events(
                    &world_arc,
                    &mut self.walker,
                    &mut self.preparation,
                    &self.remote_positions,
                    &self.remote_poses,
                    &self.remote_lifts,
                    sound_on,
                    now_ms,
                    self.elapsed_sec,
                );
            }
        }

        // 8. Step Native Audio (BGM + Craft/Invite/LevelUp SFX + Mute Toggles)
        let in_game = self.session.in_game_world();
        {
            let music_on = self.model.system_options[ui::SystemOption::Music.index()];
            let sound_on = self.model.system_options[ui::SystemOption::Sound.index()];
            let (map_name, craft_serial, has_invite, hero_lv) = FBS_WORLD
                .lock()
                .unwrap()
                .as_ref()
                .map(|w| {
                    let invite = w.pending_team_invitation.is_some()
                        || w.pending_team_application.is_some()
                        || w.pending_friend_invitation.is_some()
                        || w.pending_trade_invitation.is_some()
                        || w.guild.pending_invitation.is_some()
                        || !w.guild.pending_applications.is_empty();
                    (
                        w.char.map.clone(),
                        w.craft_effect_start.as_ref().map(|(s, _)| *s),
                        invite,
                        Some(w.char.level),
                    )
                })
                .unwrap_or_default();
            self.audio_ctrl.step(
                music_on,
                sound_on,
                in_game,
                &map_name,
                craft_serial,
                has_invite,
                hero_lv,
            );
        }

        // 9. Throttled Delta Snapshot Projection (`SectionCache`)
        let _ = had_cmds;
        let cur_world_rev = FBS_WORLD_REVISION.load(Ordering::Relaxed);
        if had_user_cmds
            || !in_game
            || cur_world_rev != self.cached_world_rev
            || now_ms.saturating_sub(self.last_snapshot_ms) >= 85
        {
            self.last_snapshot_ms = now_ms;
            let all = cfg!(test) || (e2e_rpc::is_running() && !frame_cost::recording());
            let build = if all {
                mobile_bridge::snapshot::LazyBuild::All
            } else {
                mobile_bridge::snapshot::LazyBuild::None
            };
            frame_cost::timed("tick.snapshot", || self.publish_snapshot(now_ms, build));
        }
    }

    fn drain_console_commands(&mut self, now_ms: u64) {
        let cmds: Vec<String> = CMDS.lock().unwrap().drain(..).collect();
        if cmds.is_empty() {
            return;
        }
        let world = FBS_WORLD.lock().unwrap().clone().unwrap_or_default();
        for raw in cmds {
            let c = raw.trim();
            if c.is_empty() {
                continue;
            }
            let parts: Vec<&str> = c.split_whitespace().collect();
            match parts.as_slice() {
                ["walk", x, y] => {
                    if let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>()) {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                        request_walk_path(&mut self.walker, glam::Vec2::new(x, y));
                    }
                }
                ["portal", pid] => net::send_use_portal(pid),
                ["click", name] => {
                    if let Some(ent) = world.entities.iter().find(|e| e.name == *name) {
                        if let Some(act) = world_entity_interaction(&world, ent) {
                            interact_or_request_approach(
                                &mut self.walker,
                                &mut self.actions,
                                act,
                                &ent.id,
                                glam::Vec2::new(ent.x as f32, ent.y as f32),
                            );
                        }
                    }
                }
                ["clickid", id] => {
                    if let Some(ent) = world.entities.iter().find(|e| e.id == *id) {
                        if let Some(act) = world_entity_interaction(&world, ent) {
                            interact_or_request_approach(
                                &mut self.walker,
                                &mut self.actions,
                                act,
                                &ent.id,
                                glam::Vec2::new(ent.x as f32, ent.y as f32),
                            );
                        }
                    }
                }
                ["attacknow", id] => {
                    if self.walker.run_active {
                        let (x, y, dir) = movement_sync::stand_in_place(&mut self.walker);
                        net::send_bytes(&xlqy_wire::encode_stand(x, y, dir, 0, ""));
                    }
                    self.actions.push("attack", id, 0);
                }
                ["talk", id] => {
                    if let Some(ent) = world
                        .entities
                        .iter()
                        .find(|e| e.id == *id && e.kind == "npc")
                    {
                        self.walker.pending = Some(("talk".into(), ent.id.clone(), 0));
                        let target = glam::Vec2::new(ent.x as f32, ent.y as f32);
                        self.walker.pending_target = Some(target);
                        request_walk_path(&mut self.walker, target);
                    } else {
                        self.actions.push("talk", id, 0);
                    }
                }
                ["autoplay"] => {
                    let view = ASSISTANT_SERVER_VIEW.lock().unwrap().clone();
                    let req_id = ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
                    if view.can_stop() {
                        net::send_bytes(&xlqy_wire::encode_assistant_stop(
                            req_id,
                            view.run_id,
                            view.runtime_revision,
                        ));
                    } else if view.can_start() {
                        net::send_bytes(&xlqy_wire::encode_assistant_start(
                            req_id,
                            view.runtime_revision,
                            view.config_revision,
                        ));
                    }
                }
                ["preparecast", dur_s, skill_id] => {
                    if let Ok(dur) = dur_s.parse::<u32>() {
                        self.preparation.active = Some(ActiveCastPreparation {
                            cast_id: "debug-cast".into(),
                            skill_id: (*skill_id).into(),
                            skill_name: (*skill_id).into(),
                            actor_action: "法术".into(),
                            started_at_ms: now_ms,
                            duration_ms: dur,
                        });
                    }
                }
                ["clearpreparecast"] => {
                    self.preparation.active = None;
                }
                ["setupbaractors"] => {
                    net::send_bytes(&xlqy_wire::encode_debug_actor_bars("", false, false));
                }
                ["previewactor", template_id] => {
                    net::send_bytes(&xlqy_wire::encode_debug_actor_bars(
                        template_id,
                        false,
                        false,
                    ));
                }
                ["previewpetcombat", template_id] => {
                    net::send_bytes(&xlqy_wire::encode_debug_actor_bars(
                        template_id,
                        true,
                        false,
                    ));
                }
                ["previewreward", template_id] => {
                    net::send_bytes(&xlqy_wire::encode_debug_actor_bars(
                        template_id,
                        false,
                        true,
                    ));
                }
                ["engageexistingactor", actor_id, x_s, y_s] => {
                    if let (Ok(x), Ok(y)) = (x_s.parse::<u16>(), y_s.parse::<u16>()) {
                        net::send_bytes(&xlqy_wire::encode_debug_engage_existing_actor(
                            actor_id, x, y,
                        ));
                    }
                }
                ["talknow", id] => {
                    if self
                        .walker
                        .pending
                        .as_ref()
                        .is_some_and(|(a, tid, _)| a == "talk" && tid == *id)
                    {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                        self.walker.target = None;
                        self.walker.waypoints.clear();
                        self.walker.route_destination = None;
                        self.walker.path_waiting = false;
                    }
                    self.actions.push("talk", id, 0);
                }
                ["cleartalkpending", id] => {
                    if self
                        .walker
                        .pending
                        .as_ref()
                        .is_some_and(|(a, tid, _)| a == "talk" && tid == *id)
                    {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                        self.walker.target = None;
                        self.walker.waypoints.clear();
                        self.walker.route_destination = None;
                        self.walker.path_waiting = false;
                    }
                }
                [verb] => self.actions.push(verb, "", 0),
                [verb, arg] => self.actions.push(verb, arg, 0),
                [verb, arg, idx_s] => {
                    let idx = idx_s.parse::<u64>().unwrap_or(0);
                    self.actions.push(verb, arg, idx);
                }
                _ => {}
            }
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
    }

    fn step_session(&mut self, now_dur: Duration) {
        let mut events = runtime::reconnect::poll(now_dur);
        match (self.session.pending_logout, self.logout_deadline) {
            (None, _) => self.logout_deadline = None,
            (Some(_), None) => self.logout_deadline = Some(now_dur + Duration::from_secs(8)),
            (Some(_), Some(dl)) if now_dur >= dl => {
                self.logout_deadline = None;
                events.push(xlqy_app::SessionEvent::LogoutTimedOut);
            }
            (Some(_), Some(_)) => {}
        }

        for event in events {
            if matches!(
                event,
                xlqy_app::SessionEvent::ConnectionLost
                    | xlqy_app::SessionEvent::ConnectionInterrupted
                    | xlqy_app::SessionEvent::BackToLogin
                    | xlqy_app::SessionEvent::LogoutTimedOut
            ) {
                assistant_window::clear_session(&mut ASSISTANT_SERVER_VIEW.lock().unwrap());
                runtime::send_gate::close();
            }
            if matches!(
                event,
                xlqy_app::SessionEvent::ConnectionLost
                    | xlqy_app::SessionEvent::ConnectionInterrupted
                    | xlqy_app::SessionEvent::BackToLogin
                    | xlqy_app::SessionEvent::LogoutTimedOut
                    | xlqy_app::SessionEvent::LoginSucceeded(_)
            ) {
                ranking_inbox::reset();
                runtime::inbox::reset_screen_inboxes();
                assistant_window::reset();
            }
            runtime::reconnect::observe_event(&event);
            for effect in xlqy_app::update_session(&mut self.session, event) {
                if let Some(frame) = xlqy_wire::session_link::lobby_frame(&effect) {
                    net::send_bytes(&frame);
                    continue;
                }
                match effect {
                    xlqy_app::SessionEffect::Connect {
                        account,
                        password,
                        remember_account,
                        resume_token,
                    } => {
                        ranking_inbox::reset();
                        runtime::inbox::reset_screen_inboxes();
                        assistant_window::reset();
                        assistant_window::clear_session(&mut ASSISTANT_SERVER_VIEW.lock().unwrap());
                        net::set_remembered_account(remember_account.then_some(account.as_str()));
                        runtime::reconnect::cancel_scheduled();
                        runtime::send_gate::close();
                        if !self.session.reconnecting() {
                            *FBS_WORLD.lock().unwrap() = None;
                            FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
                            self.walker = Walker::default();
                            self.mobile_runtime = Default::default();
                            self.last_mount_sent_ms = None;
                            self.pending_mount_target = None;
                            // A new login starts with clean windows but keeps 系统设置.
                            let prefs = prefs::current(&self.model);
                            self.model = ui::UiModel::default();
                            prefs::apply(&mut self.model, prefs);
                        }
                        net::connect(account, password, resume_token);
                    }
                    xlqy_app::SessionEffect::Disconnect => {
                        runtime::reconnect::cancel_scheduled();
                        net::disconnect();
                    }
                    xlqy_app::SessionEffect::CloseApp => {
                        net::disconnect();
                        CLOSE_REQUESTED.store(true, Ordering::Release);
                    }
                    xlqy_app::SessionEffect::SwitchPlayMode(target) => {
                        self.switch_play_mode(target);
                    }
                    other => runtime::reconnect::apply(other, now_dur),
                }
            }
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        runtime::inbox::follow_session(&self.session, net::send_bytes);
    }

    fn step_world_inboxes(&mut self, now_ms: u64) {
        for server_time_ms in SERVER_TIME_INBOX.lock().unwrap().drain(..) {
            self.server_timeline.0.observe(server_time_ms, now_ms);
        }
        path_correlation::expire(monotonic_elapsed());

        let peer_requests = {
            let world_guard = FBS_WORLD.lock().unwrap();
            let events: Vec<_> = MOVEMENT_TRANSPORT_INBOX.lock().unwrap().drain(..).collect();
            if let Some(world) = world_guard.as_ref() {
                let placement_rev = FBS_PLACEMENT_REVISION.load(Ordering::Relaxed);
                if xlqy_movement::apply_placement(&mut self.walker, world, placement_rev) {
                    self.walker.smooth_camera_ready = false;
                }
                let local_actor_id = format!("entity/player/{}", world.char.name);
                self.remote_motions.0.set_map(&world.char.map);
                for jump in REMOTE_JUMP_INBOX.lock().unwrap().drain(..) {
                    if jump.entity_id != local_actor_id {
                        self.remote_motions.0.apply_jump(&jump, now_ms);
                    }
                }
                let mut reqs = Vec::new();
                for ev in events {
                    match ev {
                        MovementTransportEvent::Typed(typed) => {
                            self.apply_typed_motion(world, &local_actor_id, typed, now_ms);
                        }
                        MovementTransportEvent::PeerManual(manual) => {
                            if let Some(r) = movement_sync::peer_manual_path::apply_event(
                                world,
                                &mut self.remote_motions,
                                manual,
                                now_ms,
                            ) {
                                reqs.push(r);
                            }
                        }
                        MovementTransportEvent::LocalRun { destination } => {
                            defer_local_run_destination(&mut self.walker, destination);
                        }
                    }
                }
                reqs.extend(movement_sync::peer_manual_path::apply_frame(
                    world,
                    &mut self.remote_motions,
                    Vec::new(),
                    now_ms,
                ));
                reqs
            } else {
                Vec::new()
            }
        };
        for req in peer_requests {
            net::fetch_remote_path(req);
        }

        for (x, y, accepted) in MOVE_INBOX.lock().unwrap().drain(..) {
            movement_sync::apply_move_result(&mut self.walker, (x, y), accepted);
        }
        if let Some(reply) = PATH_INBOX.lock().unwrap().take() {
            let _ = movement_sync::apply_path_reply(&mut self.walker, &self.grid, &reply);
        }
        if let Some(res) = MAP_INBOX.lock().unwrap().take() {
            self.grid.apply_resource(res, |rel| {
                if rel.is_empty() {
                    String::new()
                } else {
                    static_asset_url(rel)
                }
            });
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        world_scene::advance_local_swing(&mut self.walker, self.elapsed_sec);
    }

    fn apply_typed_motion(
        &mut self,
        world: &ui::WorldSnapshot,
        local_actor_id: &str,
        event: xlqy_core::ActorMotionEvent,
        now_ms: u64,
    ) {
        match event {
            xlqy_core::ActorMotionEvent::Reset => {
                self.remote_motions.0.reset(&world.char.map);
                self.walker.server_motion = None;
            }
            xlqy_core::ActorMotionEvent::Plan(plan) => {
                if plan.actor_id == local_actor_id {
                    if plan.map_id != self.walker.last_map
                        || self
                            .walker
                            .server_motion
                            .as_ref()
                            .is_some_and(|c| c.movement_id() >= plan.movement_id)
                    {
                        return;
                    }
                    let started = self
                        .server_timeline
                        .0
                        .local_time_for(plan.server_started_at_ms, now_ms);
                    if let Some(track) = xlqy_core::ActorMotionTrack::new(plan, started) {
                        let sample = track.sample(now_ms);
                        self.walker.pos = glam::Vec2::new(sample.position.x, sample.position.y);
                        self.walker.prev_tick_pos = self.walker.pos;
                        self.walker.tick_interpolating = false;
                        self.walker.last_server = self.walker.pos;
                        self.walker.have_pos = true;
                        self.walker.target = None;
                        self.walker.waypoints.clear();
                        self.walker.route_destination = None;
                        self.walker.pending_source_destination = None;
                        self.walker.path_waiting = false;
                        self.walker.run_active = false;
                        self.walker.checkpoint_elapsed = 0.0;
                        self.walker.server_motion = Some(track);
                    }
                } else {
                    let started = self
                        .server_timeline
                        .0
                        .local_time_for(plan.server_started_at_ms, now_ms);
                    self.remote_motions
                        .0
                        .apply_plan_blended(plan, started, now_ms);
                }
            }
            xlqy_core::ActorMotionEvent::Reaffirmed(ev) => {
                if ev.actor_id == local_actor_id {
                    if ev.map_id == self.walker.last_map {
                        if let Some(track) = self.walker.server_motion.as_mut() {
                            track.apply_reaffirm(&ev, now_ms);
                        }
                    }
                } else {
                    self.remote_motions.0.apply_reaffirm(&ev, now_ms);
                }
            }
            xlqy_core::ActorMotionEvent::Stopped(stopped) => {
                if stopped.actor_id == local_actor_id {
                    if self
                        .walker
                        .server_motion
                        .as_ref()
                        .is_some_and(|t| t.accepts_stop(&stopped))
                    {
                        self.walker.pos =
                            glam::Vec2::new(f32::from(stopped.x), f32::from(stopped.y));
                        self.walker.prev_tick_pos = self.walker.pos;
                        self.walker.tick_interpolating = false;
                        self.walker.last_server = self.walker.pos;
                        self.walker.facing =
                            movement_sync::source_direction_vector(stopped.direction);
                        self.walker.moving = false;
                        self.walker.server_motion = None;
                        if let (Some((act, arg, idx)), Some(target)) =
                            (self.walker.pending.clone(), self.walker.pending_target)
                        {
                            if movement_sync::pending_action_in_range(
                                &act,
                                (self.walker.pos.x, self.walker.pos.y),
                                (target.x, target.y),
                            ) {
                                self.actions.push(&act, &arg, idx);
                                self.walker.pending = None;
                                self.walker.pending_target = None;
                                self.walker.target = None;
                                self.walker.waypoints.clear();
                                self.walker.route_destination = None;
                                self.walker.path_waiting = false;
                            }
                        }
                    }
                } else {
                    self.remote_motions.0.apply_stop(&stopped, now_ms);
                }
            }
        }
    }

    fn step_ui_state(&mut self, direct_events: Vec<ui::UiEvent>, now_ms: u64) {
        self.model.clock_ms = now_ms;
        let (authoritative_cursor, enhance_prompt, craft_prompt) = {
            let mut guard = FBS_WORLD.lock().unwrap();
            let enhance_prompt = guard.as_mut().and_then(|w| w.enhance_prompt.take());
            let craft_prompt = guard.as_mut().and_then(|w| w.craft_prompt.take());
            if enhance_prompt.is_some() || craft_prompt.is_some() {
                FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
            }
            // The guide's lines go to the system log, not into a window.
            if self.model.chat_notice.is_some() {
                if let Some(world) = guard.as_mut() {
                    xlqy_core::action_feedback::log_chat_notice(&mut self.model, world);
                    FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
                }
            }
            let world = guard.as_ref().unwrap_or(&EMPTY_WORLD);
            let assistant_open = self.model.is_open(ui::WindowId::Assistant);
            // It copies every NPC of the map, so not on each frame.
            let observed = (
                world.char.map.clone(),
                self.grid.loaded_for.clone(),
                self.grid.npc_placements.len(),
                assistant_open,
            );
            if self.observed_map.as_ref() != Some(&observed) {
                xlqy_core::assistant::tasks::observe_map(
                    &mut self.model.assistant.tasks,
                    &world.char.map,
                    &self.grid.loaded_for,
                    &self.grid.npc_placements,
                    assistant_open,
                );
                self.observed_map = Some(observed);
            }
            self.model.pk.sync(world);
            // Immediately drop target lock & pending melee chase when the target dies,
            // despawns, or leaves the 440x340 combat lock window!
            if let Some(locked_id) = self.model.locked_target_id.as_deref() {
                let hx = if self.walker.have_pos {
                    self.walker.pos.x
                } else {
                    world.char.x as f32
                };
                let hy = if self.walker.have_pos {
                    self.walker.pos.y
                } else {
                    world.char.y as f32
                };
                let keep_lock = world.entities.iter().find(|e| e.id == locked_id).is_some_and(|e| {
                    e.state != 8
                        && e.kind != "corpse"
                        && !corpse_peeling::is_dead_enemy(e)
                        && (e.x as f32 - hx).abs() <= 440.0
                        && (e.y as f32 - hy).abs() <= 340.0
                });
                if !keep_lock {
                    if self
                        .walker
                        .pending
                        .as_ref()
                        .is_some_and(|(act, tid, _)| act == "attack" && tid == locked_id)
                    {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                    }
                    self.model.locked_target_id = None;
                    self.ui_rev = self.ui_rev.wrapping_add(1);
                }
            }
            let trade_active = !world.trade.partner.is_empty();
            if trade_active && !self.trade_was_active {
                let _ = ui::reduce(&mut self.model, ui::UiEvent::OpenWindow(ui::WindowId::Trade));
                self.ui_rev = self.ui_rev.wrapping_add(1);
            } else if !trade_active && self.trade_was_active {
                social_commands::trade_ended(&mut self.model);
                self.ui_rev = self.ui_rev.wrapping_add(1);
            }
            self.trade_was_active = trade_active;
            (
                ui::slot_occupant(world, ui::SlotRef::Cursor),
                enhance_prompt,
                craft_prompt,
            )
        };
        if let Some((action, ok, sentence)) = craft_prompt {
            let _ = ui::reduce(
                &mut self.model,
                ui::UiEvent::CraftPrompt {
                    action,
                    ok,
                    sentence,
                },
            );
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        if let Some(sentence) = enhance_prompt {
            let _ = ui::reduce(&mut self.model, ui::UiEvent::EnhancePrompt(sentence));
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        // Lock order: read ACTIVE_SHEET before FBS_WORLD.
        let craft_shown = ACTIVE_SHEET.lock().unwrap().as_str() == "craft";
        let sheet_events = if self.session.in_game_world() {
            let guard = FBS_WORLD.lock().unwrap();
            let world = guard.as_ref().unwrap_or(&EMPTY_WORLD);
            self.craft_sheet.step(&self.model, world, craft_shown, now_ms)
        } else {
            self.craft_sheet.reset();
            Vec::new()
        };
        for ev in sheet_events {
            apply_ui_event(&mut self.model, ev, &mut self.actions);
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        let (auto_step, ae_changed) = FBS_WORLD
            .lock()
            .unwrap()
            .as_mut()
            .map(|w| {
                let before = w.auto_enhance.clone();
                let workshop_open =
                    self.model.is_open(ui::WindowId::LifeSkill) || w.equipment_upgrade.open;
                let step = auto_enhance_frame_impl::tick(w, workshop_open, now_ms);
                let changed = w.auto_enhance != before;
                if changed {
                    FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
                }
                (step, changed)
            })
            .unwrap_or((false, false));
        if ae_changed {
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        if auto_step {
            apply_ui_event(
                &mut self.model,
                ui::UiEvent::AutoEnhance(xlqy_core::auto_enhance::AutoEnhanceUiEvent::Step),
                &mut self.actions,
            );
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        let cursor_matches = match (&authoritative_cursor, &self.model.carried) {
            (None, None) => true,
            (None, Some(c)) => c.source != ui::SlotRef::Cursor,
            (Some(_), Some(c)) if c.source != ui::SlotRef::Cursor => true,
            (Some(item), Some(c)) => {
                c.source == ui::SlotRef::Cursor && c.item.name == item.name && c.item.qty == item.qty
            }
            (Some(_), None) => false,
        };
        if !cursor_matches {
            let _ = ui::reduce(
                &mut self.model,
                ui::UiEvent::SyncServerCursor(authoritative_cursor),
            );
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        for ev in direct_events {
            apply_ui_event(&mut self.model, ev, &mut self.actions);
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        if self.model.pk.logout_countdown.is_some() {
            apply_ui_event(
                &mut self.model,
                ui::UiEvent::Pk(xlqy_core::pk_mode::PkUiEvent::LogoutTick),
                &mut self.actions,
            );
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        let screen_events: Vec<_> = shop_windows::drain()
            .into_iter()
            .chain(ranking_inbox::drain())
            .chain(runtime::inbox::player_log::drain())
            .chain(runtime::inbox::afk::drain())
            .chain(runtime::inbox::welfare::drain())
            .chain(runtime::inbox::mailbox::drain())
            .chain(assistant_window::drain())
            .chain(runtime::inbox::afk::missing(&self.model))
            .collect();
        if !screen_events.is_empty() {
            for ev in screen_events {
                apply_ui_event(&mut self.model, ev, &mut self.actions);
            }
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        let inbox_cmds: Vec<String> = UI_INBOX.lock().unwrap().drain(..).collect();
        for c in inbox_cmds {
            if let Some(cmd) = assistant::ui::parse_semantic_command(c.trim()) {
                assistant::ui::apply_semantic_command(cmd);
                self.ui_rev = self.ui_rev.wrapping_add(1);
                continue;
            }
            let parsed = {
                let w_clone = FBS_WORLD.lock().unwrap().clone();
                ui::parse_event(c.trim(), w_clone.as_ref().unwrap_or(&EMPTY_WORLD))
            };
            if let Some(ev) = parsed {
                apply_ui_event(&mut self.model, ev, &mut self.actions);
                self.ui_rev = self.ui_rev.wrapping_add(1);
            }
        }
    }

    fn step_walker_and_camera(&mut self, dt: f32, now_ms: u64) {
        if !self.session.in_game_world() {
            return;
        }
        let timers = FBS_WORLD
            .lock()
            .unwrap()
            .as_ref()
            .map(|w| w.control)
            .unwrap_or_default();
        if xlqy_movement::observe_control(&mut self.walker, timers, self.elapsed_sec) {
            if let Some(target) = self.walker.pending_target {
                request_walk_path(&mut self.walker, target);
            }
        }
        xlqy_movement::advance_clock(&mut self.walker, dt);
        if !world_click::step_jump(&mut self.walker, &self.grid, self.elapsed_sec, dt) {
            self.step_run(dt, now_ms);
        }
        self.step_camera(dt);
    }

    fn step_run(&mut self, dt: f32, now_ms: u64) {
        if self.walker.pending.is_none() {
            self.walker.pending_unrouted = false;
        }
        {
            let seq = LAST_ACTION_OUTCOME_SEQ.load(Ordering::Relaxed);
            let seen = self.walker.chase_seen_seq.replace(seq);
            if seen.is_some_and(|s| s != seq) {
                let chase = LAST_ACTION_OUTCOME.lock().unwrap().clone().and_then(|outcome| {
                    let world = FBS_WORLD.lock().unwrap();
                    world.as_ref().and_then(|w| {
                        let refused = xlqy_movement::RefusedAction {
                            kind: outcome.kind,
                            result: outcome.result,
                            reason: &outcome.reason,
                            actor_id: &outcome.actor_id,
                            target_id: &outcome.target_id,
                        };
                        xlqy_movement::refused_repeat_target(
                            refused,
                            &self.walker,
                            w,
                            |world, entity| world_entity_interaction(world, entity) == Some("attack"),
                        )
                    })
                });
                if let Some((target_id, target)) = chase {
                    interact_or_request_approach(
                        &mut self.walker,
                        &mut self.actions,
                        "attack",
                        &target_id,
                        target,
                    );
                }
            }
        }
        if let Some((action, argument, _)) = self.walker.pending.as_ref() {
            let valid = FBS_WORLD
                .lock()
                .unwrap()
                .as_ref()
                .is_none_or(|w| pending_entity_action_valid(w, action, argument));
            if !valid {
                self.walker.pending = None;
                self.walker.pending_target = None;
            }
        }
        let frame = xlqy_movement::StepFrame {
            now_ms,
            delta_seconds: dt,
            speed: movement_sync::current_run_speed(),
        };
        let mut out = Vec::new();
        xlqy_movement::walk_step(
            &mut self.walker,
            frame,
            &self.grid,
            &movement_sync::StoreWorld,
            &mut out,
        );
        movement_sync::send(out, |a, arg, idx| self.actions.push(a, arg, idx));

        if self.walker.route_unreachable && xlqy_movement::take_route_unreachable(&mut self.walker, now_ms) {
            if let Some(world) = FBS_WORLD.lock().unwrap().as_mut() {
                xlqy_core::action_feedback::push_system_line(
                    world,
                    xlqy_core::tr!("无法到达目标位置").to_owned(),
                );
                FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
            }
        }

    }

    /// A tap on the world, or the place a held key was pointed at.
    fn touch_world(
        &mut self,
        aim: Option<world_click::Aim>,
        at: (f32, f32),
        viewport: (f32, f32),
    ) {
        if !self.session.in_game_world() {
            return;
        }
        // CRITICAL: clone and release `FBS_WORLD` first! Walking and acting
        // lock it again (`movement_sync::run_context()`).
        let Some(world) = FBS_WORLD.lock().unwrap().clone() else {
            return;
        };
        let acted = world_scene::touch(
            aim,
            at,
            viewport,
            &world,
            &mut self.model,
            &mut self.walker,
            &self.grid,
            &self.remote_positions,
            &mut self.actions,
            &self.world_render,
        );
        if acted {
            world_click::stop_guide(&mut self.mobile_runtime.guide, &mut self.model);
        }
        self.ui_rev = self.ui_rev.wrapping_add(1);
    }

    fn step_camera(&mut self, dt: f32) {
        // Camera follow & smooth scroll (supports continuous 0.5x–2.0x pinch-to-zoom + settings presets)
        self.save_changed_settings();
        let settings_zoom = self.model.settings.world_zoom.factor();
        if (settings_zoom - self.last_settings_zoom).abs() > 0.001 {
            self.last_settings_zoom = settings_zoom;
            self.pinch_zoom = None;
        }
        let zoom = self.pinch_zoom.unwrap_or(settings_zoom).clamp(0.5, 2.0);
        self.walker.view = movement_sync::WorldView::with_zoom(zoom);
        let (hero_pos, drawn) = if self.walker.have_pos {
            (self.walker.pos, self.walker.display_pos())
        } else {
            let char_pos = FBS_WORLD
                .lock()
                .unwrap()
                .as_ref()
                .map_or(glam::Vec2::ZERO, |w| glam::Vec2::new(w.char.x as f32, w.char.y as f32));
            (char_pos, char_pos)
        };
        let smooth_scroll = self.model.system_options[ui::SystemOption::SmoothScroll.index()];
        map_view::follow_camera(&mut self.walker, hero_pos, drawn, smooth_scroll, dt);
    }

    fn flush_actions(&mut self, now_ms: u64) {
        runtime::latency::send_due_ping(net::try_send_bytes);
        if let Some((due_ms, target_mounted)) = self.pending_mount_target {
            if now_ms >= due_ms {
                self.pending_mount_target = None;
                self.last_mount_sent_ms = Some(now_ms);
                if self.walker.moving
                    || self.walker.run_active
                    || self.walker.path_waiting
                    || self.walker.server_motion.is_some()
                    || self.walker.act == "打坐"
                {
                    let (x, y, dir) = movement_sync::stand_in_place(&mut self.walker);
                    net::send_stand(x, y, dir);
                }
                net::send_bytes(&xlqy_wire::encode_client_command(
                    &xlqy_app::ClientCommand::SetMount {
                        mounted: target_mounted,
                    },
                ));
            }
        }
        if self.actions.0.is_empty() {
            return;
        }

        struct NativeTransport;
        impl action_dispatch::UiActionTransport for NativeTransport {
            type Error = std::convert::Infallible;
            fn send_flatbuffer(&mut self, payload: &[u8]) -> Result<(), Self::Error> {
                net::send_bytes(payload);
                Ok(())
            }
        }

        let mut transport = NativeTransport;
        let world_arc = self.sync_cached_world();
        let world: &ui::WorldSnapshot = &world_arc;
        let hero_pos = if self.walker.have_pos {
            self.walker.pos
        } else {
            glam::Vec2::new(world.char.x as f32, world.char.y as f32)
        };
        let auto = xlqy_movement::auto_target(&world, self.model.locked_target_id.as_deref(), hero_pos);
        let cursor = action_dispatch::SkillCursor {
            hovered_id: auto.entity().map(|e| e.id.clone()),
            point: auto.entity().map(|e| (e.x.max(0) as u16, e.y.max(0) as u16)),
        };

        for action in self.actions.0.drain(..) {
            match action {
                QueuedAction::Routed(a, _arg, idx) if a == "follownearby" => {
                    if let Some(target) = world
                        .entities
                        .iter()
                        .filter(|e| e.kind == "player")
                        .nth(idx as usize)
                    {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                        request_walk_path(
                            &mut self.walker,
                            glam::Vec2::new(target.x as f32, target.y as f32),
                        );
                    }
                }
                QueuedAction::Routed(a, arg, idx) => {
                    world_scene::predict_local_attack(
                        &self.walker,
                        &world,
                        &a,
                        &arg,
                        self.elapsed_sec,
                    );
                    let _ = action_dispatch::dispatch_ui_action_at(
                        &mut transport,
                        &world,
                        &a,
                        &arg,
                        idx,
                        &cursor,
                    );
                }
                QueuedAction::Typed(command) => {
                    if let xlqy_app::ClientCommand::RequestRanking(cat) = command {
                        ranking_inbox::send(cat, net::try_send_bytes);
                    } else if let xlqy_app::ClientCommand::SetMount { mounted } = command {
                        if let Some(last_ms) = self
                            .last_mount_sent_ms
                            .filter(|&last| now_ms.saturating_sub(last) < 1_350)
                        {
                            self.pending_mount_target = Some((last_ms + 1_350, mounted));
                        } else {
                            self.pending_mount_target = None;
                            self.last_mount_sent_ms = Some(now_ms);
                            if self.walker.moving
                                || self.walker.run_active
                                || self.walker.path_waiting
                                || self.walker.server_motion.is_some()
                                || self.walker.act == "打坐"
                            {
                                let (x, y, dir) = movement_sync::stand_in_place(&mut self.walker);
                                net::send_stand(x, y, dir);
                            }
                            net::send_bytes(&xlqy_wire::encode_client_command(&command));
                        }
                    } else {
                        net::send_bytes(&xlqy_wire::encode_client_command(&command));
                    }
                }
                QueuedAction::NavigateTaskNpc(query_index) => {
                    if let Ok((x, y)) =
                        screen_ui::tasks::navigation::current_map_destination(&world, query_index)
                    {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                        request_walk_path(&mut self.walker, glam::Vec2::new(x, y));
                    }
                }
                QueuedAction::NavigateNpc { x, y, .. } => {
                    if x >= 0 && y >= 0 {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                        request_walk_path(&mut self.walker, glam::Vec2::new(x as f32, y as f32));
                    }
                }
                QueuedAction::AppearanceAction(app_act) => {
                    let (x, y, dir) = movement_sync::stand_in_place(&mut self.walker);
                    net::send_bytes(&xlqy_wire::encode_stand(x, y, dir, app_act, ""));
                }
            }
        }
    }

    /// A window is about to read this section: build it if it is stale.
    fn lazy_section(&mut self, name: &str) -> String {
        if !self.section_cache.full_map().contains_key(name) {
            let now_ms = (monotonic_elapsed().as_secs_f64() * 1_000.0).round().max(0.0) as u64;
            self.publish_snapshot(now_ms, mobile_bridge::snapshot::LazyBuild::Only(name));
        }
        self.section_cache.full_map().get(name).unwrap_or(&Value::Null).to_string()
    }

    fn publish_snapshot(&mut self, now_ms: u64, build: mobile_bridge::snapshot::LazyBuild) {
        let rev = SNAPSHOT_REV.load(Ordering::Acquire).wrapping_add(1);
        let in_game = self.session.in_game_world();
        let world_rev = FBS_WORLD_REVISION.load(Ordering::Relaxed);
        let placement_rev = FBS_PLACEMENT_REVISION.load(Ordering::Relaxed);
        let asst_stamp = {
            let v = ASSISTANT_SERVER_VIEW.lock().unwrap();
            (
                v.run_id,
                v.runtime_revision,
                v.config_revision,
                v.config_editor.dirty,
                v.phase as u8,
                v.run_checkbox_checked,
            )
        };
        let active_sheet = ACTIVE_SHEET.lock().unwrap().clone();
        let conn = net::conn_display();

        // Never hold `FBS_WORLD` across `update_snapshot` (prevents any lock-order inversion)
        let world_arc = self.sync_cached_world();
        let world: &ui::WorldSnapshot = &world_arc;
        let location = in_game.then(|| {
            let mut loc = screen_ui::hud::location::project(world, &self.walker, placement_rev);
            loc.search = self
                .walker
                .route_destination
                .or(self.walker.target)
                .map(|p| (p.x, p.y));
            loc
        });

        let delta = mobile_bridge::snapshot::update_snapshot(
            &mut self.section_cache,
            rev,
            in_game,
            now_ms,
            self.ui_rev,
            world_rev,
            asst_stamp,
            &active_sheet,
            conn,
            &self.session,
            world,
            &self.model,
            &self.walker,
            &self.grid,
            location.as_ref(),
            &self.preparation,
            &self.dialogue_state,
            self.elapsed_sec,
            &self.mobile_runtime.guide,
            build,
        );

        // Only advance SNAPSHOT_REV when at least one section or connection state changed
        let actual_in_game = delta.get("inGame").and_then(Value::as_bool).unwrap_or(false);
        let conn_str = delta.get("conn").and_then(Value::as_str).unwrap_or("").to_owned();
        let meta_changed =
            self.last_pub_in_game != Some(actual_in_game) || self.last_pub_conn != conn_str;
        let section_changed = if actual_in_game {
            delta.len() > 4
        } else {
            let cur_sess = delta.get("session").cloned().unwrap_or(Value::Null);
            if cur_sess != self.last_pregame_session {
                self.last_pregame_session = cur_sess;
                true
            } else {
                false
            }
        };

        if meta_changed || section_changed || rev <= 2 {
            self.last_pub_in_game = Some(actual_in_game);
            self.last_pub_conn = conn_str;
            if frame_cost::recording() {
                for (name, section) in &delta {
                    if section.is_object() || section.is_array() {
                        let bytes = section.to_string().len() as u32;
                        frame_cost::record(&format!("bytes.{name}"), bytes);
                    }
                }
            }
            if let Ok(d_str) = serde_json::to_string(&Value::Object(delta)) {
                *LAST_DELTA_JSON.lock().unwrap() = d_str;
            }
            // Avoid cloning/serializing the full 150 KB map 12x/sec during normal Release gameplay;
            // only eagerly materialize `FULL_SNAPSHOT_JSON` on phase transitions or when E2E/tests run!
            if meta_changed
                || rev <= 2
                || (e2e_rpc::is_running() && !frame_cost::recording())
                || cfg!(test)
            {
                if let Ok(f_str) =
                    serde_json::to_string(&Value::Object(self.section_cache.full_map().clone()))
                {
                    *FULL_SNAPSHOT_JSON.lock().unwrap() = f_str;
                }
            }
            SNAPSHOT_REV.store(rev, Ordering::Release);
        }
    }
}

// ── Godot 4 GDExtension Entrypoint & `XlqyBridge` Node ───────────────────────
struct XlqyGodotExtension;

#[cfg(target_os = "android")]
#[global_allocator]
static ALLOCATOR: small_alloc::SmallAlloc = small_alloc::SmallAlloc;

#[gdextension]
unsafe impl ExtensionLibrary for XlqyGodotExtension {
    /// Android keeps the process of an app that has quit. Godot cannot start a
    /// second time in it, so the next tap on the icon would show a dead screen:
    /// a quit ends the process here. A restart (a logic update) needs the rest
    /// of Godot's shutdown, which starts the new process and ends this one.
    #[cfg(target_os = "android")]
    fn on_stage_deinit(stage: godot::init::InitStage) {
        unsafe extern "C" {
            fn _exit(status: i32) -> !;
        }
        if stage == godot::init::InitStage::MainLoop
            && !Os::singleton().is_restart_on_exit_set()
        {
            save_before_quit();
            // SAFETY: plain libc call; nothing of this process is used again.
            unsafe { _exit(0) }
        }
    }
}

/// Close the socket and, in the 单机版, save every character and stop the local
/// server (blocks up to 15 s). Does nothing the second time.
fn save_before_quit() {
    if offline::view().phase != offline::Phase::Off {
        net::disconnect();
        offline::stop_for_quit(Duration::from_secs(15));
    }
}

#[derive(GodotClass)]
#[class(base = Node)]
pub struct XlqyBridge {
    base: Base<Node>,
    core: GameCore,
    store: Option<Arc<apk_pack::NativeAssetStore>>,
    tex_cache: Option<tex_cache::GodotTextureCache>,
    audio_cache: audio::GodotAudioCache,
}

#[godot_api]
impl INode for XlqyBridge {
    fn init(base: Base<Node>) -> Self {
        Self {
            base,
            core: GameCore::default(),
            store: None,
            tex_cache: None,
            audio_cache: audio::GodotAudioCache::default(),
        }
    }

    fn exit_tree(&mut self) {
        // Main.gd calls this before quitting; a tree torn down any other
        // way still saves the 单机版.
        self.prepare_quit();
    }

    fn ready(&mut self) {
        let mut apk_path: Option<PathBuf> = None;
        let mut files_dir: Option<PathBuf> = None;
        let mut local_assets_dir: Option<PathBuf> = None;
        let mut ws_url = std::env::var("XLQY_WS_URL").unwrap_or_default();
        let mut probe_version: Option<u32> = None;
        let mut force_outdated = false;
        let mut e2e_port: Option<u16> = None;
        let mut app_package = String::new();

        let os = Os::singleton();
        let mut all_args = Vec::new();
        for a in os.get_cmdline_args().as_slice() {
            all_args.push(a.to_string());
        }
        for a in os.get_cmdline_user_args().as_slice() {
            all_args.push(a.to_string());
        }

        for arg in &all_args {
            if let Some(v) = arg.strip_prefix("--xlqy-apk-path=") {
                if !v.is_empty() {
                    apk_path = Some(PathBuf::from(v));
                }
            } else if let Some(v) = arg.strip_prefix("--xlqy-files-dir=") {
                if !v.is_empty() {
                    files_dir = Some(PathBuf::from(v));
                }
            } else if let Some(v) = arg.strip_prefix("--xlqy-assets-dir=") {
                if !v.is_empty() {
                    local_assets_dir = Some(PathBuf::from(v));
                }
            } else if let Some(v) = arg.strip_prefix("--xlqy-ws=") {
                if !v.is_empty() {
                    ws_url = v.to_owned();
                }
            } else if let Some(v) = arg.strip_prefix("--xlqy-probe-version=") {
                probe_version = v.parse::<u32>().ok();
            } else if arg == "--xlqy-force-outdated=1" {
                force_outdated = true;
            } else if let Some(v) = arg.strip_prefix("--xlqy-e2e-port=") {
                e2e_port = v.parse::<u16>().ok();
            } else if let Some(v) = arg.strip_prefix("--xlqy-package=") {
                app_package = v.to_owned();
            }
        }

        // Desktop/macOS local dev fallback for `assets/` if present
        if local_assets_dir.is_none() && apk_path.is_none() {
            let candidate = PathBuf::from("../../assets");
            if candidate.is_dir() {
                local_assets_dir = Some(candidate);
            }
        }

        let store = Arc::new(apk_pack::NativeAssetStore::new(
            apk_path.as_deref(),
            local_assets_dir.as_deref(),
        ));

        let raw_cfg = store.read_apk_meta_file("xlqy-update.cfg").unwrap_or_default();
        logic_update::bridge::start_from_godot(files_dir.as_deref(), &raw_cfg);
        let mut kv_release = String::new();
        let mut kv_ws = String::new();
        for line in raw_cfg.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                match k.trim() {
                    "release" | "bundledRelease" => kv_release = v.trim().to_owned(),
                    "ws_url" | "wsUrl" => kv_ws = v.trim().to_owned(),
                    _ => {}
                }
            }
        }
        let cfg_json: Value = serde_json::from_str(&raw_cfg).unwrap_or_else(|_| json!({}));

        let bundled_release = if !kv_release.is_empty() {
            kv_release
        } else {
            cfg_json["bundledRelease"]
                .as_str()
                .or_else(|| cfg_json["release"].as_str())
                .unwrap_or("local-dev")
                .to_owned()
        };

        let effective_ws = if !ws_url.is_empty() {
            ws_url
        } else if !kv_ws.is_empty() {
            kv_ws
        } else {
            cfg_json["wsUrl"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| "wss://game.example.com/ws".to_owned())
        };

        version_gate::configure(
            effective_ws.clone(),
            bundled_release,
            probe_version.and_then(|v| u8::try_from(v).ok()),
        );

        net::configure(effective_ws, files_dir.clone(), Arc::clone(&store));
        // Before the first frame: the login page is drawn in this language.
        xlqy_core::i18n::set_ui_locale(phone_settings::remembered_locale(files_dir.as_deref()));
        // 单机版 (docs/mobile-redesign.md §15): the last mode chosen on the
        // login screen. The local server is this build's own, so the
        // version gate does not apply to it.
        let play_mode = offline::load_play_mode(files_dir.as_deref());
        self.core.play_mode = play_mode;
        self.core.files_dir = files_dir.clone();
        self.core.offline_store = Some(Arc::clone(&store));
        self.core.load_settings();
        if play_mode == xlqy_app::PlayMode::Offline {
            net::use_offline_preferences(true);
            version_gate::settle_offline();
            self.core.start_offline();
        } else if force_outdated {
            version_gate::mark_outdated("客户端版本已经过期，请更新客户端");
        } else {
            version_gate::start_probe();
        }

        // The E2E control port opens only when a test launch asks for it.
        if let Some(port) = e2e_port {
            e2e_rpc::set_asset_store(Arc::clone(&store));
            e2e_rpc::set_package(app_package);
            e2e_rpc::start(port);
        }

        self.tex_cache = Some(tex_cache::GodotTextureCache::new(Arc::clone(&store)));
        self.store = Some(store);

        // Publish initial frame-0 snapshot immediately so UI & /health are ready
        self.core.publish_snapshot(0, mobile_bridge::snapshot::LazyBuild::All);
    }
}

#[godot_api]
impl XlqyBridge {
    #[func]
    pub fn tick(&mut self, delta: f32) {
        frame_cost::frame_started();
        if let Some(tc) = self.tex_cache.as_mut() {
            frame_cost::timed("uploads", || tc.pump_uploads());
        }
        let core = &mut self.core;
        frame_cost::timed("tick", || core.tick(delta));
    }

    #[func]
    pub fn poll_snapshot_json(&self, last_rev: i64) -> GString {
        let cur = SNAPSHOT_REV.load(Ordering::Acquire) as i64;
        if cur == last_rev {
            return GString::new();
        }
        if last_rev <= 0 || cur.saturating_sub(last_rev) > 1 {
            if let Ok(f_str) =
                serde_json::to_string(&Value::Object(self.core.section_cache.full_for_ui()))
            {
                *FULL_SNAPSHOT_JSON.lock().unwrap() = f_str.clone();
                return GString::from(&f_str);
            }
            return GString::from(&*FULL_SNAPSHOT_JSON.lock().unwrap());
        }
        GString::from(&*LAST_DELTA_JSON.lock().unwrap())
    }

    /// One of `LAZY_SECTIONS`, for the window that is about to read it.
    #[func]
    pub fn section_json(&mut self, name: GString) -> GString {
        GString::from(&self.core.lazy_section(&name.to_string()))
    }

    /// A test measures frame times: no test reports meanwhile ([`frame_cost`]).
    #[func]
    pub fn is_measuring(&self) -> bool {
        frame_cost::recording()
    }

    /// A picture read back from a transparent viewport has its colours already
    /// multiplied by alpha; drawing needs them plain.
    #[func]
    pub fn straight_alpha(mut image: Gd<Image>) -> Gd<Image> {
        image.convert(godot::classes::image::Format::RGBA8);
        let mut data = image.get_data();
        unmultiply(data.as_mut_slice());
        let (w, h) = (image.get_width(), image.get_height());
        image.set_data(w, h, false, godot::classes::image::Format::RGBA8, &data);
        image
    }

    #[func]
    pub fn note_cost(&self, part: GString, micros: i64) {
        frame_cost::record(&part.to_string(), micros.clamp(0, i64::from(u32::MAX)) as u32);
    }

    #[func]
    pub fn full_snapshot_json(&self) -> GString {
        GString::from(&*FULL_SNAPSHOT_JSON.lock().unwrap())
    }

    #[func]
    pub fn act(&self, verb: GString, arg: GString, a: i32, b: i32) {
        enqueue_mobile_cmd(verb.to_string(), arg.to_string(), a, b);
    }

    #[func]
    pub fn set_active_sheet(&self, sheet: GString) {
        *ACTIVE_SHEET.lock().unwrap() = sheet.to_string();
    }

    #[func]
    pub fn is_e2e_active(&self) -> bool {
        e2e_rpc::is_running()
    }

    #[func]
    pub fn set_hud_layout(&self, rects_json: GString, texts_dict: VarDictionary) {
        if !e2e_rpc::is_running() {
            return;
        }
        *HUD_LAYOUT_JSON.lock().unwrap() = rects_json.to_string();
        let mut map = HashMap::with_capacity(texts_dict.len());
        for (k, v) in texts_dict.iter_shared() {
            map.insert(k.to_string(), v.to_string());
        }
        e2e_rpc::set_hud_texts(map);
    }

    #[func]
    pub fn remove_hud_keys(&self, keys: PackedStringArray) {
        if !e2e_rpc::is_running() {
            return;
        }
        let vec: Vec<String> = keys.as_slice().iter().map(|s| s.to_string()).collect();
        e2e_rpc::remove_hud_keys(&vec);
    }

    #[func]
    pub fn update_render_report(&mut self, vp_w: f32, vp_h: f32, win_w: f32, win_h: f32, fps: f64) {
        if !e2e_rpc::is_running() || frame_cost::recording() {
            return;
        }
        let vram_bytes = self
            .tex_cache
            .as_ref()
            .map_or(0, |tc| tc.vram_bytes());
        let in_game = self.core.session.in_game_world();
        let world_arc = self.core.sync_cached_world();
        let world: &ui::WorldSnapshot = &world_arc;

        let hero_pos = if self.core.walker.have_pos {
            self.core.walker.pos
        } else {
            glam::Vec2::new(world.char.x as f32, world.char.y as f32)
        };
        // The view the last frame was drawn with (`world_scene::draw_world`).
        let view = map_view::view_geometry(
            vp_w,
            vp_h,
            self.core.walker.view.zoom(),
            map_view::camera_follow(&self.core.walker, world),
            self.core.grid.world_w,
            self.core.grid.world_h,
        );
        let map_view::ViewGeometry {
            zoom,
            scale,
            half_w,
            half_h,
            cam,
        } = view;
        let tc = self.tex_cache.as_ref();
        let (failed_textures, prefetches) = tc.map_or((0, 0), |tc| tc.failure_stats());
        let (loaded, loading, _) = tc.map_or((0, 0, 0), |tc| tc.stats());
        let failed_keys = tc.map_or_else(Vec::new, |tc| tc.failed_keys(12));

        let base_map = world.char.map.split('@').next().unwrap_or(&world.char.map);
        let map_identity_ready =
            in_game && !base_map.is_empty() && self.core.grid.loaded_for == base_map;
        let bg_ready = map_identity_ready && self.core.world_render.map_tiles_loaded;
        let player_ready = in_game
            && !world.char.name.is_empty()
            && self.core.world_render.player_sprite_loaded;

        let entities: Vec<Value> = if in_game {
            world
                .entities
                .iter()
                .enumerate()
                .map(|(idx, e)| {
                    let mut proj = e.clone();
                    if let Some(&(dir, app, st)) = self.core.remote_poses.get(idx) {
                        proj.direction = dir;
                        proj.appearance_action = app;
                        proj.state = st;
                    }
                    let act_str = world_overlays::remote_action_select(&proj).unwrap_or("站立");
                    // Where the frame drew it, in canvas pixels (what a tap must hit).
                    let drawn = self
                        .core
                        .remote_positions
                        .get(idx)
                        .map_or(glam::Vec2::new(e.x as f32, e.y as f32), |p| glam::Vec2::new(p.x, p.y));
                    let on_screen = view.world_to_screen(vp_w, vp_h, drawn);
                    json!({
                        "id": e.id,
                        "name": e.name,
                        "label": world_overlays::entity_label(&proj),
                        "kind": e.kind,
                        "state": proj.state,
                        "hp": e.hp,
                        "hp_max": e.hp_max,
                        "x": e.x,
                        "y": e.y,
                        "authoritative_world_x": e.x,
                        "authoritative_world_y": e.y,
                        "screen_x": (e.x as f32) - cam.x,
                        "screen_y": (e.y as f32) - cam.y,
                        "view_x": on_screen.x,
                        "view_y": on_screen.y,
                        "action": act_str,
                        "on_sale": e.on_sale,
                        "dead": corpse_peeling::is_dead_enemy(e),
                    })
                })
                .collect()
        } else {
            Vec::new()
        };

        let (low_memory, reclaimed) = tc.map_or((false, 0), |tc| tc.reclaim_stats());
        // Everything the engine holds, not only what the cache counts.
        let engine_texture_bytes = godot::classes::Performance::singleton()
            .get_monitor(godot::classes::performance::Monitor::RENDER_TEXTURE_MEM_USED)
            as u64;

        let report = json!({
            "ready": SNAPSHOT_REV.load(Ordering::Acquire) > 0,
            "frame_rendered": true,
            "engine": "godot-4.7-native",
            "eguiNodeCount": 0,
            "ui_render_tree": { "nodes": [] },
            "ui_trace": { "nodes": [] },
            "viewportWidth": win_w,
            "viewportHeight": win_h,
            "canvasWidth": vp_w,
            "canvasHeight": vp_h,
            "fps": fps,
            "vramBytes": vram_bytes,
            "engineTextureBytes": engine_texture_bytes,
            "lowMemory": low_memory,
            "texturesReclaimed": reclaimed,
            "heldPoses": self.core.world_render.fallback_tex.len(),
            "inGame": in_game,
            "loadedMap": self.core.grid.loaded_for,
            "map_name": world.char.map,
            "map": map_view::map_report(
                &world.char.map,
                bg_ready,
                self.core.world_render.map_stats,
                (loaded, loading, failed_textures),
                &failed_keys,
            ),
            "asset_stream": {
                "failures": failed_textures,
                "prefetches": prefetches,
            },
            "camera": {
                "scale": scale,
                "world_zoom": zoom,
                "phone_world_scale": map_view::PHONE_WORLD_SCALE,
                "x": cam.x,
                "y": cam.y,
                "player_x": hero_pos.x,
                "player_y": hero_pos.y,
                "world_viewport": {
                    "min_x": cam.x - half_w,
                    "max_x": cam.x + half_w,
                    "min_y": cam.y - half_h,
                    "max_y": cam.y + half_h,
                },
            },
            "fireworks": fireworks::report(&self.core.world_render.fireworks, self.core.elapsed_sec),
            "player": {
                "name": world.char.name,
                "sprite_drawn": player_ready,
                "mount_sprite_drawn": world.char.mount && player_ready,
                "predicted": [hero_pos.x, hero_pos.y],
                "motion": {
                    "moving_frames": self.core.world_render.hero_motion.moving_frames,
                    "frozen_frames": self.core.world_render.hero_motion.frozen_frames,
                },
                "moving": self.core.walker.moving,
                "run_active": self.core.walker.run_active,
            },
            "last_action_seq": LAST_ACTION_OUTCOME_SEQ.load(Ordering::Relaxed),
            "cast_preparation": self.core.preparation.active.as_ref().map(|a| json!({
                "cast_id": a.cast_id,
                "skill_id": a.skill_id,
                "skill_name": a.skill_name,
            })),
            "audio": {
                "musicEnabled": self.core.audio_ctrl.music_enabled,
                "soundEnabled": self.core.audio_ctrl.sound_enabled,
                "desiredBgmUri": self.core.audio_ctrl.desired_bgm_uri,
                "bgmPlaying": audio::current_telemetry().bgm_playing,
                "bgmUri": audio::current_telemetry().bgm_uri,
                "activeSfxVoices": audio::current_telemetry().active_sfx_voices,
                "totalSfxPlayed": audio::current_telemetry().total_sfx_played,
            },
            "entities": entities,
        });
        e2e_rpc::set_render_report(report.to_string());
    }

    #[func]
    pub fn take_input_fills(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        for (hud_id, val) in e2e_rpc::take_pending_input_fills() {
            let mut d = VarDictionary::new();
            d.set("hudId", hud_id);
            d.set("value", val);
            out.push(&d);
        }
        out
    }

    #[func]
    pub fn take_hud_scrolls(&self) -> PackedStringArray {
        if !e2e_rpc::is_running() {
            return PackedStringArray::new();
        }
        let mut out = PackedStringArray::new();
        for hud_id in e2e_rpc::take_pending_hud_scrolls() {
            out.push(&GString::from(&hud_id));
        }
        out
    }

    #[func]
    pub fn draw_world(
        &mut self,
        mut canvas: Gd<Node2D>,
        vp_w: f32,
        vp_h: f32,
        font: Option<Gd<Font>>,
    ) {
        let in_game = self.core.session.in_game_world();
        let now_ms = (monotonic_elapsed().as_secs_f64() * 1_000.0).round().max(0.0) as u64;
        // Read cached `Arc<WorldSnapshot>` without holding `FBS_WORLD` during rendering!
        let world_arc = self.core.sync_cached_world();
        let world: &ui::WorldSnapshot = &world_arc;
        let Some(tc) = self.tex_cache.as_mut() else {
            return;
        };
        let drawing = Instant::now();
        world_scene::draw_world(
            &mut canvas,
            vp_w,
            vp_h,
            font.as_ref(),
            in_game,
            world,
            &self.core.model,
            &self.core.walker,
            &self.core.grid,
            &self.core.remote_positions,
            &self.core.remote_poses,
            &self.core.remote_lifts,
            &self.core.preparation,
            &mut self.core.world_render,
            tc,
            self.core.elapsed_sec,
            now_ms,
        );
        frame_cost::record("draw", drawing.elapsed().as_micros() as u32);
    }

    #[func]
    pub fn world_tap(&mut self, sx: f32, sy: f32, vp_w: f32, vp_h: f32) {
        self.core.touch_world(None, (sx, sy), (vp_w, vp_h));
    }

    /// The key `kind` was held and then pointed at a place in the world.
    #[func]
    pub fn world_aim(&mut self, kind: GString, slot: i32, sx: f32, sy: f32, vp_w: f32, vp_h: f32) {
        if let Some(aim) = world_click::Aim::parse(&kind.to_string(), slot) {
            self.core.touch_world(Some(aim), (sx, sy), (vp_w, vp_h));
        }
    }

    #[func]
    pub fn get_texture(&mut self, uri: GString) -> Option<Gd<ImageTexture>> {
        let s = uri.to_string();
        if s.is_empty() {
            return None;
        }
        self.tex_cache
            .as_mut()?
            .get_or_request(&s)
            .map(|(tex, _, _)| tex)
    }

    /// The image was requested and cannot be read or decoded.
    #[func]
    pub fn texture_failed(&self, uri: GString) -> bool {
        self.tex_cache
            .as_ref()
            .is_some_and(|cache| cache.is_failed(&uri.to_string()))
    }

    /// Preview URI for character select/create hero stage (`archetype` key + `dir`).
    #[func]
    pub fn archetype_preview_uri(&self, archetype_key: GString, direction: i32, frame: i32) -> GString {
        let key = archetype_key.to_string();
        let base = format!("player/{key}");
        package_assets::frames::player::PlayerFrameKey::from_source_base(
            &base,
            Some("站立"),
            direction.rem_euclid(8) as u32,
            frame.max(0) as u32,
            0,
            0,
        )
        .map(|k| GString::from(&k.uri()))
        .unwrap_or_default()
    }

    #[func]
    pub fn load_cjk_font(&self) -> Option<Gd<FontFile>> {
        let store = self.store.as_ref()?;
        for candidate in ["fonts/cjk.ttf", "fonts/cjk-symbols.otf"] {
            if let Ok(bytes) = store.read(package_assets::AssetReference::Static(candidate)) {
                if !bytes.is_empty() {
                    let mut font = FontFile::new_gd();
                    font.set_data(&PackedByteArray::from(bytes.as_slice()));
                    return Some(font);
                }
            }
        }
        let fallback = include_bytes!(concat!(env!("OUT_DIR"), "/song12.ttf"));
        if !fallback.is_empty() {
            let mut font = FontFile::new_gd();
            font.set_data(&PackedByteArray::from(fallback.as_slice()));
            return Some(font);
        }
        None
    }

    /// The app went to the background (`true`) or came back (`false`); the
    /// socket keeps its link but polls less often while paused.
    #[func]
    pub fn set_app_paused(&mut self, paused: bool) {
        net::set_app_paused(paused);
        if paused {
            if let Some(tc) = self.tex_cache.as_mut() {
                tc.reclaim_for_background();
            }
            self.audio_cache.clear();
            // 单机版: the OS may end the process at any time from now on.
            offline::flush(Duration::from_secs(3));
        }
    }

    /// The app is about to quit: close the socket and, in the 单机版, save
    /// every character and stop the local server (blocks up to 15 s).
    #[func]
    pub fn prepare_quit(&self) {
        save_before_quit();
    }

    /// 退出游戏: the server has let the character go, the app may close.
    #[func]
    pub fn consume_close_request(&self) -> bool {
        CLOSE_REQUESTED.swap(false, Ordering::AcqRel)
    }

    #[func]
    pub fn consume_back_request(&self) -> bool {
        BACK_REQUESTED.swap(false, Ordering::AcqRel)
    }

    #[func]
    pub fn set_world_zoom(&mut self, zoom: f32) {
        let clamped = zoom.clamp(0.5, 2.0);
        self.core.pinch_zoom = Some(clamped);
        self.core.walker.view = movement_sync::WorldView::with_zoom(clamped);
        self.core.ui_rev = self.core.ui_rev.wrapping_add(1);
    }

    #[func]
    pub fn get_world_zoom(&self) -> f32 {
        self.core.walker.view.zoom().clamp(0.5, 2.0)
    }

    #[func]
    pub fn poll_audio_frame(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        let music_on = self.core.audio_ctrl.music_enabled;
        let sound_on = self.core.audio_ctrl.sound_enabled;
        d.set("musicEnabled", music_on);
        d.set("soundEnabled", sound_on);
        d.set("bgmUri", self.core.audio_ctrl.desired_bgm_uri.as_str());
        let mut sfx_arr: Array<VarDictionary> = Array::new();
        for ev in audio::drain_sfx(sound_on) {
            let mut item = VarDictionary::new();
            item.set("uri", ev.uri.as_str());
            item.set("gain", ev.gain);
            sfx_arr.push(&item);
        }
        d.set("sfx", &sfx_arr);
        d
    }

    #[func]
    pub fn load_audio_stream(&mut self, uri: GString, looped: bool) -> Option<Gd<AudioStream>> {
        let store = self.store.as_ref()?;
        self.audio_cache.load_stream(store, &uri.to_string(), looped)
    }

    #[func]
    pub fn play_ui_sfx(&self, uri: GString, gain: f32) {
        if self.core.audio_ctrl.sound_enabled {
            audio::enqueue_sfx(&uri.to_string(), gain);
        }
    }

    #[func]
    pub fn report_audio_telemetry(
        &self,
        bgm_playing: bool,
        bgm_uri: GString,
        active_sfx_voices: i32,
        total_sfx_played: i64,
    ) {
        audio::update_telemetry(
            self.core.audio_ctrl.music_enabled,
            self.core.audio_ctrl.sound_enabled,
            bgm_playing,
            bgm_uri.to_string(),
            active_sfx_voices.max(0) as u32,
            total_sfx_played.max(0) as u64,
        );
    }
}

/// RGBA8 with premultiplied colours to straight ones.
fn unmultiply(rgba: &mut [u8]) {
    for pixel in rgba.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod godot_host_tests {
    use super::*;

    #[test]
    fn unmultiply_restores_half_transparent_colours() {
        // Arrange
        let mut rgba = [100, 50, 0, 128, 9, 9, 9, 255, 0, 0, 0, 0];
        // Act
        unmultiply(&mut rgba);
        // Assert
        assert_eq!(rgba, [199, 100, 0, 128, 9, 9, 9, 255, 0, 0, 0, 0]);
    }

    #[test]
    fn game_core_publishes_initial_pregame_snapshot() {
        let mut core = GameCore::default();
        core.publish_snapshot(100, mobile_bridge::snapshot::LazyBuild::All);
        let snap: Value = serde_json::from_str(&full_snapshot_json()).expect("valid snapshot json");
        assert_eq!(snap["inGame"], false);
        assert_eq!(snap["session"]["screen"], "login");
    }

    #[test]
    fn version_gate_outdated_blocks_auto_login_and_surfaces_in_snapshot() {
        version_gate::mark_outdated("客户端版本过旧，请更新");
        let mut core = GameCore::default();
        core.tick(0.016);
        core.publish_snapshot(200, mobile_bridge::snapshot::LazyBuild::All);
        let snap: Value = serde_json::from_str(&full_snapshot_json()).expect("valid snapshot json");
        assert_eq!(snap["session"]["versionGate"], "outdated");
    }

    #[test]
    fn world_tap_on_ground_and_entity_never_reentrantly_locks_fbs_world() {
        // Arrange: populate live `FBS_WORLD` exactly like an active Android session in `杭州城`
        let mut w = ui::WorldSnapshot::default();
        w.char.name = "释明空法师2".into();
        w.char.map = "杭州城".into();
        w.char.x = 160 * 64 + 32;
        w.char.y = 208 * 32 + 16;
        w.char.life = [900, 1000];
        w.char.speed = 8;
        let mut mantis = ui::Entity::default();
        mantis.id = "entity/monster/mantis-1".into();
        mantis.name = "螳螂".into();
        mantis.kind = "enemy".into();
        mantis.x = w.char.x + 64;
        mantis.y = w.char.y;
        mantis.hp = 120;
        mantis.hp_max = 120;
        w.entities.push(mantis);
        *FBS_WORLD.lock().unwrap() = Some(w);
        FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);

        let mut core = GameCore::default();
        core.walker.pos = glam::Vec2::new(160.0 * 64.0 + 32.0, 208.0 * 32.0 + 16.0);
        core.walker.have_pos = true;
        core.walker.last_map = "杭州城".into();

        // Act 1: tap open ground — intentionally does NOT walk hero on mobile (8-way D-pad only!)
        let world_snapshot = FBS_WORLD.lock().unwrap().clone().unwrap();
        world_scene::touch(
            None,
            (820.0, 400.0),
            (1280.0, 570.0),
            &world_snapshot,
            &mut core.model,
            &mut core.walker,
            &core.grid,
            &core.remote_positions,
            &mut core.actions,
            &core.world_render,
        );
        assert!(core.walker.target.is_none());

        // Act 2: tap living enemy selects target lock; once enemy dies, `step_ui_state` clears lock immediately!
        let scale = (1280.0_f32 / 800.0).max(570.0 / 600.0);
        let enemy_sx = 640.0 + 64.0 * scale;
        let enemy_sy = 285.0 - 20.0 * scale;
        world_scene::touch(
            None,
            (enemy_sx, enemy_sy),
            (1280.0, 570.0),
            &world_snapshot,
            &mut core.model,
            &mut core.walker,
            &core.grid,
            &core.remote_positions,
            &mut core.actions,
            &core.world_render,
        );
        assert_eq!(
            core.model.locked_target_id.as_deref(),
            Some("entity/monster/mantis-1")
        );

        // Kill the monster in `FBS_WORLD` -> `step_ui_state` must clear `locked_target_id`!
        if let Some(live) = FBS_WORLD.lock().unwrap().as_mut() {
            live.entities[0].hp = 0;
            live.entities[0].state = 8;
        }
        core.step_ui_state(Vec::new(), 600);
        assert_eq!(core.model.locked_target_id, None);
    }

    #[test]
    fn tapping_a_monster_with_a_living_pet_makes_it_the_pets_combat_object() {
        // Arrange: source GameMain.cpp:686 stores the clicked monster in
        // `m_Spc.m_Object`; the owner's pet adopts it (KmNpc.cpp:1136-1146).
        let mut world = ui::WorldSnapshot::default();
        world.char.name = "宠物主人".into();
        world.char.map = "杭州城".into();
        world.char.life = [900, 1000];
        let mut monster = ui::Entity::default();
        monster.id = "entity/monster/wolf-1".into();
        monster.kind = "enemy".into();
        monster.interaction = ui::EntityInteraction::PassiveAttack;
        monster.hp = 120;
        let mut pet = ui::Entity::default();
        pet.id = "entity/pet/1".into();
        pet.kind = "pet".into();
        pet.owner_name = "宠物主人".into();
        pet.hp = 50;
        world.entities = vec![monster.clone(), pet];
        let mut actions = Actions::default();

        // Act
        world_scene::publish_combat_object(&world, &monster, &mut actions);

        // Assert
        assert!(matches!(
            actions.0.as_slice(),
            [QueuedAction::Typed(xlqy_app::ClientCommand::Companion(
                xlqy_app::companions::CompanionCommand::CombatObject { target_id, .. }
            ))] if target_id == "entity/monster/wolf-1"
        ));
    }

    /// A hero standing at a cell centre beside a dead monster `dx` world
    /// pixels to its right, on a 1280 x 570 phone canvas. `drawn` is the
    /// visible box of its last 死亡 frame around the feet (left, top, right,
    /// bottom), measured from the original art.
    fn corpse_tap_core(name: &str, dx: i64, drawn: [f32; 4]) -> (GameCore, ui::WorldSnapshot) {
        let mut world = ui::WorldSnapshot::default();
        world.char.name = "剥取者".into();
        world.char.map = "杭州城".into();
        world.char.x = 160 * 64 + 32;
        world.char.y = 208 * 32 + 16;
        world.char.life = [900, 1000];
        let mut corpse = ui::Entity::default();
        corpse.id = "entity/monster/corpse-1".into();
        corpse.name = name.into();
        corpse.kind = "enemy".into();
        corpse.interaction = ui::EntityInteraction::PassiveAttack;
        corpse.hp = 0;
        corpse.hp_max = 10;
        corpse.state = 8;
        corpse.x = world.char.x + dx;
        corpse.y = world.char.y;
        world.entities.push(corpse);
        let mut core = GameCore::default();
        core.walker.pos = glam::Vec2::new(world.char.x as f32, world.char.y as f32);
        core.walker.have_pos = true;
        core.walker.last_map = "杭州城".into();
        core.world_render.corpse_boxes.insert(
            "entity/monster/corpse-1".into(),
            (
                glam::Vec2::new(drawn[0], drawn[1]),
                glam::Vec2::new(drawn[2], drawn[3]),
            ),
        );
        (core, world)
    }

    /// Tap the world point `(dx, dy)` world pixels from the hero's feet.
    fn tap_from_hero(core: &mut GameCore, world: &ui::WorldSnapshot, dx: f32, dy: f32) {
        aim_from_hero(None, core, world, dx, dy);
    }

    /// Point `(dx, dy)` world pixels off the hero, with a held key or without.
    fn aim_from_hero(
        aim: Option<world_click::Aim>,
        core: &mut GameCore,
        world: &ui::WorldSnapshot,
        dx: f32,
        dy: f32,
    ) {
        let hero = glam::Vec2::new(world.char.x as f32, world.char.y as f32);
        let screen = map_view::view_geometry(
            1280.0,
            570.0,
            core.walker.view.zoom(),
            map_view::camera_follow(&core.walker, world),
            core.grid.world_w,
            core.grid.world_h,
        )
        .world_to_screen(1280.0, 570.0, hero + glam::Vec2::new(dx, dy));
        world_scene::touch(
            aim,
            (screen.x, screen.y),
            (1280.0, 570.0),
            world,
            &mut core.model,
            &mut core.walker,
            &core.grid,
            &core.remote_positions,
            &mut core.actions,
            &core.world_render,
        );
    }

    fn peeled(core: &GameCore) -> bool {
        core.actions.0.iter().any(|action| {
            matches!(action, QueuedAction::Routed(verb, id, 0)
                if verb == "skin" && id == "entity/monster/corpse-1")
        })
    }

    #[test]
    fn tapping_a_fallen_bee_below_its_feet_peels_it() {
        // Arrange: a 蜜蜂 corpse 60 px right; its body reaches 13 px under
        // the feet line.
        let (mut core, world) = corpse_tap_core("蜜蜂", 60, [-26.0, -24.0, 27.0, 13.0]);

        // Act
        tap_from_hero(&mut core, &world, 60.0, 10.0);

        // Assert
        assert!(peeled(&core));
    }

    #[test]
    fn tapping_a_poison_bee_corpse_beside_its_feet_peels_it() {
        // Arrange: a 毒蜂 corpse whose body lies up to 60 px right of its feet.
        let (mut core, world) = corpse_tap_core("毒蜂", 60, [9.0, -34.0, 60.0, 12.0]);

        // Act
        tap_from_hero(&mut core, &world, 60.0 + 55.0, -10.0);

        // Assert
        assert!(peeled(&core));
    }

    #[test]
    fn tapping_a_far_hare_corpse_walks_there_to_peel() {
        // Arrange: a 野兔 corpse 240 px away, tapped on its body below the feet.
        let (mut core, world) = corpse_tap_core("野兔", 240, [-11.0, -2.0, 20.0, 11.0]);

        // Act
        tap_from_hero(&mut core, &world, 240.0 + 8.0, 8.0);

        // Assert
        assert!(core.actions.0.is_empty());
        assert_eq!(
            core.walker.pending,
            Some(("skin".into(), "entity/monster/corpse-1".into(), 0))
        );
    }

    #[test]
    fn tapping_the_ground_beside_a_corpse_does_not_peel_it() {
        // Arrange
        let (mut core, world) = corpse_tap_core("蜜蜂", 200, [-26.0, -24.0, 27.0, 13.0]);

        // Act: 45 px right of its feet, past the body and the finger margin.
        tap_from_hero(&mut core, &world, 200.0 + 45.0, 0.0);

        // Assert
        assert!(!peeled(&core));
        assert!(core.walker.pending.is_none());
    }

    /// A hero beside another player standing 60 px to the right, in town.
    fn person_tap_core() -> (GameCore, ui::WorldSnapshot) {
        let (core, mut world) = corpse_tap_core("占位", 60, [0.0; 4]);
        world.entities[0] = ui::Entity {
            id: "entity/player/p-1".into(),
            name: "路人乙".into(),
            kind: "player".into(),
            hp: 100,
            hp_max: 100,
            x: world.char.x + 60,
            y: world.char.y,
            ..Default::default()
        };
        (core, world)
    }

    fn menu_name(core: &GameCore) -> Option<&str> {
        core.model
            .player_menu
            .as_ref()
            .map(|menu| menu.name.as_str())
    }

    #[test]
    fn tapping_a_person_opens_the_player_menu_and_keeps_the_target() {
        // Arrange
        let (mut core, world) = person_tap_core();

        // Act
        tap_from_hero(&mut core, &world, 60.0, -20.0);

        // Assert: no walk, no command, only the menu and the target as before.
        assert_eq!(menu_name(&core), Some("路人乙"));
        assert_eq!(
            core.model.locked_target_id.as_deref(),
            Some("entity/player/p-1")
        );
        assert!(core.actions.0.is_empty());
        assert!(core.walker.pending.is_none());
    }

    #[test]
    fn tapping_a_duel_opponent_fights_and_opens_no_menu() {
        // Arrange: both sides have 切磋 on.
        let (mut core, mut world) = person_tap_core();
        world.char.pk_mode = xlqy_core::pk_mode::DUEL;
        world.entities[0].pk = i64::from(xlqy_core::pk_mode::DUEL);

        // Act
        tap_from_hero(&mut core, &world, 60.0, -20.0);

        // Assert
        assert_eq!(menu_name(&core), None);
        assert_eq!(
            core.model.locked_target_id.as_deref(),
            Some("entity/player/p-1")
        );
        assert!(core.walker.pending.is_some() || !core.actions.0.is_empty());
    }

    #[test]
    fn a_held_attack_key_strikes_the_ground_under_the_finger() {
        // Arrange
        let (mut core, world) = person_tap_core();

        // Act
        let aim = Some(world_click::Aim::Attack);
        aim_from_hero(aim, &mut core, &world, -200.0, 60.0);

        // Assert
        let cell = [(world.char.x - 200) / 64, (world.char.y + 60) / 32];
        assert!(matches!(
            core.actions.0.as_slice(),
            [QueuedAction::Typed(xlqy_app::ClientCommand::ForcedAttack { x, y })]
                if [i64::from(*x) / 64, i64::from(*y) / 32] == cell
        ));
        assert_eq!(menu_name(&core), None);
    }

    #[test]
    fn tapping_a_stall_keeper_opens_the_stall_and_no_menu() {
        // Arrange
        let (mut core, mut world) = person_tap_core();
        world.entities[0].on_sale = true;

        // Act
        tap_from_hero(&mut core, &world, 60.0, -20.0);

        // Assert
        assert_eq!(menu_name(&core), None);
        assert!(matches!(
            core.actions.0.as_slice(),
            [QueuedAction::Typed(xlqy_app::ClientCommand::Vending { .. })]
        ));
    }

    #[test]
    fn tapping_a_person_with_a_monster_or_an_npc_in_the_same_place_opens_no_menu() {
        for kind in ["enemy", "npc"] {
            // Arrange
            let (mut core, mut world) = person_tap_core();
            world.entities.push(ui::Entity {
                id: "entity/other".into(),
                name: "别的".into(),
                kind: kind.into(),
                hp: 10,
                hp_max: 10,
                ..world.entities[0].clone()
            });

            // Act
            tap_from_hero(&mut core, &world, 60.0, -20.0);

            // Assert
            assert_eq!(menu_name(&core), None, "{kind}");
        }
    }

    #[test]
    fn the_own_pet_does_not_shield_the_monster_it_fights_from_a_tap() {
        for kind in ["pet", "summon"] {
            // Arrange: the pet stands a step nearer to the finger.
            let (mut core, mut world) = person_tap_core();
            let actor = |id: &str, kind: &str, dx: i64| ui::Entity {
                id: id.into(),
                name: id.into(),
                kind: kind.into(),
                owner_name: world.char.name.clone(),
                hp: 10,
                hp_max: 10,
                x: world.char.x + dx,
                ..world.entities[0].clone()
            };
            world.entities = vec![actor("entity/own", kind, 60), actor("entity/foe", "enemy", 80)];

            // Act
            tap_from_hero(&mut core, &world, 60.0, -20.0);

            // Assert
            assert_eq!(core.model.locked_target_id.as_deref(), Some("entity/foe"), "{kind}");
        }
    }

    #[test]
    fn tapping_the_ground_opens_no_menu() {
        // Arrange
        let (mut core, world) = person_tap_core();

        // Act
        tap_from_hero(&mut core, &world, -200.0, 0.0);

        // Assert
        assert_eq!(menu_name(&core), None);
    }

    /// Run one command of the phone's windows through the shared reducer.
    fn run_verb(core: &mut GameCore, world: &ui::WorldSnapshot, verb: &str, arg: &str, a: i32) {
        let mut events = Vec::new();
        mobile_bridge::commands::execute_commands(
            vec![mobile_bridge::commands::MobileCmd {
                verb: verb.into(),
                arg: arg.into(),
                a,
                b: 0,
            }],
            &mut core.mobile_runtime,
            true,
            0.0,
            &mut Vec::new(),
            world,
            &mut core.model,
            &mut core.walker,
            &core.grid,
            &mut core.actions,
            &mut events,
            &mut core.dialogue_state,
        );
        for event in events {
            let sent = ui::reduce_with_world(&mut core.model, event, world);
            assert!(
                sent.is_empty(),
                "{verb} sent something before it was confirmed"
            );
        }
    }

    #[test]
    fn destroying_a_bag_item_asks_then_sends_the_menu_command_and_not_the_drop() {
        // Arrange
        let (mut core, mut world) = person_tap_core();
        world.bag.push(ui::ItemInstance {
            i: 12,
            name: "信物".into(),
            qty: 3,
            ..Default::default()
        });
        run_verb(&mut core, &world, "destroy_bag", "", 12);
        assert!(matches!(&core.model.modal,
            Some(ui::Modal::Confirm { msg, .. }) if msg == "确定要销毁这件物品吗？"));

        // Act
        let sent = ui::reduce_with_world(&mut core.model, ui::UiEvent::ModalConfirm, &world);

        // Assert
        let commands: Vec<_> = sent
            .into_iter()
            .map(|action| xlqy_app::ClientCommand::try_from(action).unwrap())
            .collect();
        assert_eq!(
            commands,
            [xlqy_app::ClientCommand::ItemCommand {
                command: 6,
                container: 0,
                slot: 12,
                value: String::new(),
            }]
        );
        assert!(core.actions.0.is_empty());
    }

    #[test]
    fn destroying_an_empty_slot_asks_nothing() {
        // Arrange
        let (mut core, world) = person_tap_core();

        // Act
        run_verb(&mut core, &world, "destroy_bag", "", 12);

        // Assert
        assert!(core.model.modal.is_none());
    }

    #[test]
    fn a_team_list_row_opens_the_menu_of_that_member() {
        // Arrange
        let (mut core, mut world) = person_tap_core();
        world.team.members = ["剥取者", "路人乙"]
            .map(|name| ui::TeamMember {
                name: name.into(),
                ..Default::default()
            })
            .into();

        // Act
        run_verb(&mut core, &world, "player_menu_team", "路人乙", 10);

        // Assert
        assert_eq!(
            core.model.player_menu.as_ref().map(|menu| menu.source),
            Some(xlqy_core::PlayerMenuSource::TeamHud { member_index: 1 })
        );
    }
}
