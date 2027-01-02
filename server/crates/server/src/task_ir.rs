//! Versioned TASK-002 IR model and authoritative control-flow interpreter.
//!
//! The converter compiles both legacy client dialogue scripts and server task
//! scripts into this data model. The browser never loads or executes it. Host
//! queries/mutations are supplied by the authenticated server session; TASK-003
//! through TASK-005 add durable lifecycle and transactional command semantics.

use anyhow::{anyhow, bail, Context, Result};
use chrono::{Datelike, Timelike};
use rand::Rng;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use uuid::Uuid;
#[cfg(test)]
mod always_open_window_tests;
#[cfg(test)]
mod ascension_exp_pills_tests;
pub(crate) mod carried;
#[cfg(test)]
mod carried_tests;
#[cfg(test)]
mod cash_menu_pages_tests;
mod couple_consent;
#[cfg(test)]
mod couple_consent_tests;
mod couple_rewards;
#[cfg(test)]
mod couple_rewards_tests;
#[cfg(test)]
mod dianchi_ferry_tests;
mod divorce;
#[cfg(test)]
mod divorce_tests;
pub(crate) mod eight_immortals;
#[cfg(test)]
mod equipment_upgrade_tests;
mod event_rewards;
#[cfg(test)]
mod event_rewards_tests;
mod exchange_batch;
#[cfg(test)]
mod exchange_fireworks_tests;
mod batch_use;
pub(crate) mod exp_pill;
pub(crate) mod soul_exp;
#[cfg(test)]
mod exp_pill_tests;
#[cfg(test)]
mod item_use_guards_tests;
pub(crate) mod fbs;
#[cfg(test)]
mod fbs_tests;
#[cfg(test)]
mod free_guild_creation_tests;
mod gear_class;
#[cfg(test)]
mod gear_class_tests;
mod item_origin;
#[cfg(test)]
mod item_origin_tests;
#[cfg(test)]
mod maze_route_tests;
mod masters;
#[cfg(test)]
mod masters_tests;
pub(crate) use masters::{had_apprentice_reward, ReleaseReward};
#[cfg(test)]
mod opened_quests_tests;
mod ouyezi_enhance;
#[cfg(test)]
mod ouyezi_enhance_tests;
pub(crate) use ouyezi_enhance::CONFIRM_SCRIPT as ENHANCE_CONFIRM_SCRIPT;
mod quest_pieces;
#[cfg(test)]
mod quest_pieces_tests;
#[cfg(test)]
mod quoted_name_tests;
mod solo_team_gate;
mod source_if;
#[cfg(test)]
mod source_line_repairs_tests;
#[cfg(test)]
mod take_item_log_tests;
mod two_person_quests;
#[cfg(test)]
mod two_person_quests_tests;
#[cfg(test)]
mod unused_random_tests;
#[cfg(test)]
mod task_query_rows_tests;

use xlqy3_shared::item_ledger;
use xlqy3_shared::models::{
    DialogueChoice, DialogueGlyph, DialogueNodeKind, DialoguePage, DialoguePortraitKind,
    DialoguePresentation, DialogueResponseKind, Gender, Inventory, ItemContainer, ItemSlot,
    PlayerState, S2cMsg,
};


mod dialogue_advance;
mod dialogue_render;
mod dialogue_session;
mod host_helpers;
mod host_parsing;
mod host_state;
mod invoke_items_rewards;
mod invoke_npc_pet;
mod invoke_relationships;
mod invoke_stats_system;
mod invoke_team;
mod invoke_travel_recall;
mod invoke_ui_player;
mod invoke_vars_logs;
mod ir_types;
mod vm;
mod world_actions;

pub(crate) use dialogue_render::*;
pub use dialogue_session::*;
pub(crate) use host_helpers::*;
pub(crate) use host_parsing::*;
use host_state::*;
pub use ir_types::*;
pub use vm::*;
pub use world_actions::*;

#[cfg(test)]
mod tests;
