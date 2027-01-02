//! Pure, platform-agnostic UI client core for the xlqy3 Bevy/WASM game client.
//!
//! Everything a user does becomes a semantic [`event::UiEvent`]; [`reduce::reduce`]
//! is the ONLY thing that mutates [`model::UiModel`] and returns wire
//! [`event::ServerAction`]s. The whole screen is described declaratively by
//! [`view::ViewState`] ([`view::build_view`]) — the single JSON-serializable
//! source of truth that tests assert on and presentation adapters consume.
//!
//! Desktop and mobile are just two views of THIS same state (mobile = a different
//! presentation in the web client, not a separate binary). No Bevy or WASM here.
#![allow(dead_code)]

pub mod action_feedback;
pub mod activity_hub;
pub mod activity_shortcuts;
pub mod afk;
pub mod animation;
pub mod appearance_action;
pub mod assistant;
pub mod auto_enhance;
pub mod backend;
pub mod chat_player_menu;
pub mod chat_route;
pub mod chat_window;
pub mod daily_panel;
pub mod control_state;
pub mod craft_box;
pub mod craft_start;
pub mod dialogue;
pub mod equipment_progression;
pub mod equipment_inlay;
pub mod equipment_recycle;
pub mod equipment_refine;
pub mod equipment_upgrade;
pub mod equipment_workshop;
pub mod event;
pub mod experience;
pub mod guide_links;
pub mod i18n;
mod sale_gate;
mod show_exit;
mod item_menu_gate;
pub mod item_catalogue;
pub mod item_hint;
pub mod jump;
pub mod map_presentation;
pub mod map_resource;
pub mod model;
pub mod motion_lifecycle;
pub mod movement;
pub mod navigation;
pub mod nearby_roster;
pub mod npc_search;
pub mod npc_task_marks;
pub mod online_presence;
pub mod open_requests;
pub mod player_log;
pub mod pk_mode;
pub mod player_menu;
pub mod player_sheet;
pub mod quest_tracker;
pub mod ranking;
pub mod reduce;
pub mod remote_motion;
pub mod remote_presentation;
pub mod server_motion;
pub mod server_timeline_anchor;
pub mod shop;
pub mod sim;
mod stat;
pub mod skill_hint;
pub mod skill_presentation;
pub mod skill_progress;
pub mod skill_targeting;
pub mod skill_view;
pub mod system_settings;
pub mod source_bytes;
pub mod task_tree;
pub mod task_query;
pub mod team_hud;
pub mod team_modes;
pub mod text;
pub mod v3_ui;
pub mod titles;
pub mod view;
pub mod warehouse;
pub mod feedback;
pub mod mailbox;
pub mod mailbox_window;
pub mod stage_clear;
pub mod fireworks;
pub mod welfare;
pub mod wayfinding;
pub mod world;
mod world_map;

pub use animation::*;
pub use appearance_action::*;
pub use assistant::*;
pub use backend::*;
pub use chat_route::*;
pub use control_state::{
    entity_is_stealthed_from_viewer, entity_stealth_alpha, ControlClock, ControlTimers,
};
pub use dialogue::*;
pub use event::*;
pub use experience::*;
pub use map_presentation::{MapPresentation, MapPresentationEvent, MapPresentationKind};
pub use map_resource::*;
pub use model::*;
pub use movement::*;
pub use npc_search::*;
pub use online_presence::OnlineClient;
pub use player_menu::{player_menu_actions, PlayerMenuSource};
pub use reduce::*;
pub use remote_motion::*;
pub use server_motion::*;
pub use server_timeline_anchor::ServerTimelineAnchor;
pub use shop::*;
pub use sim::*;
pub use skill_presentation::*;
pub use skill_targeting::{
    is_skill_lockable_actor, locked_target, source_quick_skill_aim,
    source_quick_skill_aim_with_locked, source_skill_aim, SkillAim,
};
pub use source_bytes::*;
pub use task_tree::{task_timer_seconds_left, task_tree_rows, TaskTreeRow};
pub use task_query::{project_task_query, QueryRowView, TaskQueryView};
pub use team_hud::{team_hud_rows, TeamHudRow};
pub use text::*;
pub use view::*;
pub use world::*;
pub use world_map::{world_map_position, WORLD_MAP_SIZE};
