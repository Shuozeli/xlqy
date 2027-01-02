//! fbs `S2cWorldSnapshot` → owned `xlqy_core::world::WorldSnapshot`.
//!
//! The server sends an initial/resync `S2cWorldSnapshot` baseline, then typed
//! events. This module converts both into the client's owned typed
//! `WorldSnapshot`. Wire-agnostic core never sees a flatbuffer.

use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::FlatBufferBuilder;
#[cfg(test)]
use xlqy_app::ClientCommand;
#[cfg(test)]
use xlqy_core::view::{Gender, ItemKind};
#[cfg(test)]
use xlqy_core::world::*;
#[cfg(test)]
use xlqy_core::{
    DialogueChoice, DialogueNodeKind, DialoguePortraitKind, MapNpcBehavior, SkillPresentationKind,
    TeamExpMode, TeamItemMode, VendingCommand,
};

mod apply;
mod assistant_commands;
mod assistant_state;
mod c2s_assistant_team;
mod c2s_basic;
mod c2s_dispatch;
mod c2s_guild;
mod c2s_items_skills;
mod control_timers;
mod entity_visuals;
mod enum_maps;
mod guild_kinds;
mod inventory;
mod item_definition;
mod item_instance;
mod motion_kinds;
mod open_requests;
mod player_overlay;
mod s2c_decode;
mod s2c_kind;
mod shop_entry;
mod snapshot_entity;
mod snapshot_items_skills;
mod snapshot_social;
mod snapshot_world;
mod task_log;

pub use apply::{
    apply_s2c_to_world, hydrate_floor_item_visuals, merge_world_snapshot,
};
use apply::hydrate_item_definition_ids;
pub use assistant_commands::{
    encode_assistant_combat_config, encode_assistant_config, encode_assistant_exchange,
    encode_assistant_snapshot_request, encode_assistant_start, encode_assistant_stop,
};
pub(crate) use assistant_state::assistant_config;
pub use assistant_state::{
    AssistantActivityConfigState, AssistantConfigState, AssistantControlResult,
    AssistantServerState, AssistantSkillConditionState, AssistantSkillSlotState,
    AssistantStatisticsState, AssistantTargetFilterState, AssistantTargetPreferenceState,
};
pub use c2s_assistant_team::{
    encode_friend_add, encode_friend_decision, encode_friend_inspect, encode_friend_relation_set,
    encode_friend_remove, encode_team_command, encode_trade_action,
    encode_trade_invitation_decision, encode_trade_request,
};
pub(crate) use c2s_basic::finish_c2s;
pub use c2s_basic::{
    encode_alloc_stat, encode_buy_item, encode_chat, encode_equip, encode_login,
    encode_map_request, encode_move, encode_move_bag_item, encode_move_item, encode_open_shop,
    encode_path_request, encode_quit, encode_revive, encode_run, encode_sell_item,
    encode_set_mount, encode_set_pk_mode, encode_sit, encode_stand, encode_transfer_store_gold,
    encode_unequip, UiActionEncodeError,
};
pub use c2s_dispatch::{encode_client_command, encode_ui_action};
pub use crate::attack::{encode_attack, encode_forced_attack};
pub use c2s_guild::*;
pub use c2s_items_skills::{
    encode_assign_quick_skill, encode_buy_vending_item, encode_clear_quick_skill, encode_craft,
    encode_craft_prompt, encode_debug_actor_bars, encode_debug_engage_existing_actor,
    encode_debug_skill_fixture, encode_debug_skill_state_fixture, encode_drop_item,
    encode_item_command, encode_item_service, encode_pickup, encode_set_portrait, encode_sort_bag,
    encode_split_item, encode_upgrade_skill, encode_use_bag_item, encode_use_bag_items,
    encode_use_portal, encode_use_quick_item, encode_use_skill, encode_use_skill_with_action_id,
    encode_vending_command,
};
pub use entity_visuals::{hydrate_entity_visuals, take_entity_visual_fallback_notices};
pub use inventory::InventoryPatch;
pub(crate) use item_instance::shown_item;
pub use motion_kinds::{
    encode_move_command, ActionOutcome, EntityMoveKind, EntityMovement, LobbyCharacter, MoveAck,
    MoveAckKind, MoveCommand, MoveCommandKind, MoveInputKind, MovePoint, MoveRejectReason,
    ResourceErrorKind, ScreenFade, TaskSnapshotProjection,
};
pub use s2c_decode::decode_s2c;
pub use s2c_kind::S2cKind;
pub(crate) use snapshot_entity::sprite;
pub use snapshot_world::{
    decode_catalogue_frame, decode_s2c_frame, decode_world_snapshot, world_from_snapshot,
};

// Re-exports used by child submodules (`super::*`) and tests.
#[cfg(test)]
use apply::direction_from_delta;
use c2s_assistant_team::build_assistant_config;
use enum_maps::{item_kind, s, shop_currency, source_wu_xing};
#[cfg(test)]
use enum_maps::gender;
#[cfg(test)]
use item_definition::item_def;
use item_instance::item_instance_from_slot;
#[cfg(test)]
use motion_kinds::{
    entity_move_kind, fbs_move_command_kind, fbs_move_input_kind, move_ack_kind, move_point,
    move_reject_reason,
};
#[cfg(test)]
use snapshot_entity::{entity, entity_from_npc_view, entity_kind_label, profession_label};
use snapshot_items_skills::{item_req, item_stats};
#[cfg(test)]
use snapshot_social::task_variables_from_task_snapshot;
#[cfg(test)]
use task_log::{quests_from_task_snapshot, task_objective_kind_label, task_status_label};

#[cfg(test)]
#[path = "assistant_item_metadata_tests.rs"]
mod assistant_item_metadata_tests;
#[cfg(test)]
#[path = "treasure_readiness/mod.rs"]
mod treasure_readiness;
#[cfg(test)]
#[path = "corpse_fade_sprite_tests.rs"]
mod corpse_fade_sprite_tests;
#[cfg(test)]
#[path = "decode/team_application_tests.rs"]
mod team_application_tests;
#[cfg(test)]
#[path = "decode/open_request_tests.rs"]
mod open_request_tests;
#[cfg(test)]
#[path = "decode/item_instance_tests.rs"]
mod item_instance_tests;
#[cfg(test)]
#[path = "decode/task_log_tests.rs"]
mod task_log_tests;
#[cfg(test)]
#[path = "decode_tests.rs"]
mod tests;
