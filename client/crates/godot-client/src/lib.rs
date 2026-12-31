//! Native Godot 4.7 GDExtension (`xlqy-godot`) for XLQY Android & Desktop.
#![recursion_limit = "512"]
//!
//! Shares 100% of `xlqy-core`, `xlqy-app`, `xlqy-wire` (`LOGIN_VERSION = 2`),
//! `xlqy-movement`, `engine-wire` (`xlqy.eng1`), `package_assets`, `corpse_peeling`,
//! `entity_interaction`, `action_dispatch`, `assistant`, the touch-UI command and snapshot layer
//! (`mobile_commands_impl`, `mobile_snapshot_impl`) without pulling in Bevy ECS, WebView, or WASM.

use std::sync::atomic::Ordering;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

#[cfg(target_os = "android")]
use godot::classes::Os;
use godot::prelude::*;
use serde_json::Value;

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
#[path = "../../../src/runtime/guild_capabilities.rs"]
mod runtime_guild_capabilities_impl;
#[path = "../../../src/screen_ui/hud/location/model.rs"]
mod hud_location_model_impl;
#[path = "../../../src/screen_ui/hud/location/projection.rs"]
mod hud_location_proj_impl;
#[path = "../../../src/screen_ui/hud/model.rs"]
pub mod hud_model_impl;
pub(crate) use hud_location_model_impl::{HudLocation, MinimapProjection};
pub(crate) use screen_ui::hud::location;
#[path = "../../../src/screen_ui/tasks/navigation.rs"]
pub mod tasks_nav_impl;
#[path = "../../../src/movement_sync/peer_manual_path/mod.rs"]
pub mod peer_manual_path_impl;
#[path = "../../../src/game_render/input/right_click/skill.rs"]
mod right_click;
mod account_service;
mod actions;
mod assistant_commands;
mod assistant_file;
mod assistant_projection;
mod bag_shop_commands;
mod bridge_queue;
mod catalogue_memory;
mod chat_file;
mod chat_page;
mod client_log;
mod craft_projection;
mod craft_sheet;
#[cfg(test)]
mod box_scroll_tests;
#[cfg(test)]
mod craft_tests;
#[cfg(test)]
mod gd_keys_tests;
mod daily_projection;
mod details_projection;
mod dialogue_projection;
mod error_report;
mod game_core;
mod godot_bridge;
mod guide;
mod hud_projection;
mod interface_art;
mod item_light;
mod jump;
mod map_commands;
mod memory_reclaim;
mod phone_settings;
mod power_view;
mod player_menu;
mod prompt_projection;
mod social_commands;
mod social_prompts;
mod v3_pages;
mod view_json;
mod world_click;
#[path = "../../../src/screen_ui/hud/status/countdown.rs"]
mod status_countdown_impl;
mod overhead_titles;
mod title_view;
mod tutorial_page;
mod ui_event;
pub mod mobile_commands_impl;
pub mod mobile_snapshot_impl;
pub mod runtime;

pub(crate) use entity_interaction_mod::{entity_interaction, world_entity_interaction};

pub(crate) use runtime::inbox::*;
pub use runtime::send_gate as runtime_send_gate;

pub use actions::{peer_manual_run_event, peer_manual_stand_event, Actions};
pub(crate) use actions::QueuedAction;
pub use bridge_queue::{
    enqueue_console_cmd, enqueue_mobile_cmd, full_snapshot_json, trigger_back_request,
    HUD_LAYOUT_JSON, SNAPSHOT_REV,
};
pub(crate) use bridge_queue::ACTIVE_SHEET;
pub use godot_bridge::XlqyBridge;
pub use movement_sync::{RemoteMotions, ServerTimeline};
pub use preparation_lifecycle::enqueue_resource_or_item_prep;
pub use ui_event::apply_ui_event;

pub mod apk_pack;
pub mod audio;
pub mod e2e_rpc;
#[path = "inbound/mod.rs"]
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

pub mod preparation_lifecycle;
pub use preparation_lifecycle::{ActiveCastPreparation, CastPreparation};
pub mod screen_ui;
pub mod movement_sync;

pub use movement_sync::{
    defer_local_run_destination, interact_or_request_approach, request_walk_path, MapGrid, Walker,
};

pub mod mobile_bridge {
    pub use crate::mobile_commands_impl as commands;
    pub use crate::mobile_snapshot_impl as snapshot;
    pub use crate::version_gate;
}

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
    error_report::foreground(false);
}

#[cfg(test)]
mod godot_host_tests;
