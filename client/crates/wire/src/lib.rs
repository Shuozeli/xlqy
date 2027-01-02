//! P2 spike — prove the FlatBuffers generated bindings + upstream `flatbuffers`
//! runtime compile to **wasm32** and can decode an S2c message. If this builds
//! for `wasm32-unknown-unknown`, the fbs-on-wasm path is de-risked.
//!
//! Bindings are REGENERATED at build time by build.rs (flatbuffers-rs `flatc` on
//! `xlqy3/schema/protocol/*.fbs`) into `OUT_DIR` — always tracking the schema.
#![allow(clippy::all, dead_code, unused_imports)]

pub mod command_phase;
pub mod frames;
pub use frames::split_frames;

/// The complete protocol graph generated from wrapper.fbs and its includes.
pub mod proto {
    pub mod wrapper {
        include!(concat!(env!("OUT_DIR"), "/wrapper_generated.rs"));
        pub use xlqy_3 as xlqy3;
    }
}

mod appearance_extra;
mod assistant_chat;
mod attack;
pub mod catalogue_asset;
pub mod assistant_editor;
mod assistant_config_default;
mod assistant_escape;
#[cfg(test)]
mod assistant_filters;
mod assistant_learning;
mod assistant_medicine;
mod assistant_meditation;
mod assistant_statistics;
mod assistant_tasks;
mod companions;
mod equipment_inlay;
mod equipment_recycle;
mod equipment_refine;
mod equipment_upgrade;
pub mod decode;
pub mod i18n_link;
pub use i18n_link::{encode_login_localized, encode_register_localized};
mod jump;
pub use jump::encode_jump;
mod latency;
mod lobby_link;
pub use latency::encode_ping;
pub use lobby_link::{encode_create_char, encode_delete_char, encode_register, encode_select_char};

/// Login protocol version sent in `C2sLogin`; must equal the server's
/// `xlqy3_shared::LOGIN_VERSION` (source `m_CheckCode`).
/// Version 2 retired clients predating the engine envelope.
/// Version 3 widens inventory command slots to 16 bits. Both login and resume must match.
/// Version 4 adds atomic warehouse transfers and omits trailing empty bag/store cells.
pub const LOGIN_VERSION: u32 = 4;
mod map_presentation;
mod map_resource;
pub use map_resource::{decode_map_nav_digest, encode_map_nav_digest, MAP_NAV_DIGEST_VERSION};
mod motion_application;
mod result_feedback;
mod social_lines;
mod mount_appearance;
pub mod afk;
pub use afk::{decode_afk_frame, encode_afk_request, is_afk_kind};
pub mod npc_task_marks;
pub use npc_task_marks::{decode_npc_task_marks_frame, is_npc_task_marks_kind};
pub mod player_log;
pub use player_log::{decode_player_log_frame, encode_player_log_request, is_player_log_kind};
pub mod feedback;
pub use feedback::{decode_feedback_frame, encode_feedback, is_feedback_kind};
pub mod diag_log;
pub use diag_log::{decode_diag_log_frame, is_diag_log_kind, DiagLogRequest};
pub mod mailbox;
pub use mailbox::{decode_mailbox_frame, encode_mailbox_request, is_mailbox_kind};
pub mod v3;
pub use v3::{decode_v3_frame, encode_v3_action, is_v3_kind};
pub mod stage_clear;
pub use stage_clear::{decode_stage_clear_frame, is_stage_clear_kind};
pub mod welfare;
pub use welfare::{decode_welfare_frame, encode_welfare_request, is_welfare_kind};
mod ranking;
pub mod resume_link;
pub mod session_link;
#[cfg(test)]
mod summon_catalogue_tests;
pub use assistant_editor::AssistantConfigEditor;
pub use assistant_learning::encode as encode_assistant_learning;
pub use decode::{
    apply_s2c_to_world, decode_catalogue_frame, decode_s2c, decode_s2c_frame,
    decode_world_snapshot, encode_alloc_stat, encode_assign_quick_skill,
    encode_assistant_combat_config, encode_assistant_config, encode_assistant_exchange,
    encode_assistant_snapshot_request, encode_assistant_start, encode_assistant_stop, encode_attack, encode_client_command, encode_forced_attack,
    encode_debug_actor_bars, encode_debug_engage_existing_actor,
    encode_debug_skill_fixture, encode_debug_skill_state_fixture, encode_dialogue_response,
    encode_equip, encode_friend_add, encode_friend_remove, encode_login, encode_map_request,
    encode_move, encode_move_bag_item, encode_move_command, encode_path_request,
    encode_resource_action, encode_run, encode_screen_fade_complete,
    encode_set_portrait, encode_stand, encode_talk_to_npc, encode_team_command,
    encode_trade_action, encode_trade_invitation_decision, encode_trade_request, encode_ui_action,
    encode_unequip, encode_upgrade_skill, encode_use_bag_item, encode_use_portal,
    encode_use_quick_item, encode_use_skill, encode_use_skill_with_action_id,
    hydrate_entity_visuals, hydrate_floor_item_visuals, merge_world_snapshot,
    take_entity_visual_fallback_notices, world_from_snapshot, ActionOutcome,
    AssistantActivityConfigState, AssistantConfigState, AssistantServerState,
    AssistantSkillConditionState, AssistantSkillSlotState, AssistantTargetFilterState,
    AssistantTargetPreferenceState, EntityMoveKind, EntityMovement, LobbyCharacter, MoveAck,
    MoveAckKind, MoveCommand, MoveCommandKind, MoveInputKind, MovePoint, MoveRejectReason,
    ResourceErrorKind, S2cKind, ScreenFade, UiActionEncodeError,
};

/// Smoke decode: interpret `buf` as an `S2cWrapper` root (the top-level server
/// push). Returns the message-type discriminant, or an error if the buffer isn't
/// a valid flatbuffer. Exercises the runtime's verifier + accessor codegen — the
/// exact code path the real client will use.
pub fn s2c_message_kind(buf: &[u8]) -> Result<u8, flatbuffers::InvalidFlatbuffer> {
    let w = flatbuffers::root::<proto::wrapper::xlqy3::proto::S2cWrapper>(buf)?;
    Ok(w.msg_type().0)
}

/// Verify a size-prefixed client frame and return its generated union kind.
/// This keeps UI-boundary tests from depending directly on the runtime crate.
pub fn c2s_message_kind(buf: &[u8]) -> Result<u8, flatbuffers::InvalidFlatbuffer> {
    let w = flatbuffers::size_prefixed_root::<proto::wrapper::xlqy3::proto::C2sWrapper>(buf)?;
    Ok(w.msg_type().0)
}

/// A generated enum constant is reachable + usable at runtime.
pub fn item_kind_weapon_value() -> u8 {
    proto::wrapper::xlqy3::proto::ItemKind::ItemWeapon.0
}

/// Encode a minimal `S2cWorldSnapshot` (Path A full-state table) with a char name
/// + one bag item, then decode it back — proving the new snapshot table round-trips
/// through the runtime (the exact shape the client will consume).
pub fn snapshot_roundtrip(char_name: &str, item_name: &str) -> Option<(String, String)> {
    use proto::wrapper::xlqy3::proto as p;
    let mut fbb = flatbuffers::FlatBufferBuilder::new();
    let nm = fbb.create_string(char_name);
    let ch = p::SnapChar::create(
        &mut fbb,
        &p::SnapCharArgs {
            name: Some(nm),
            level: 8,
            ..Default::default()
        },
    );
    let inm = fbb.create_string(item_name);
    let it = p::SnapItem::create(
        &mut fbb,
        &p::SnapItemArgs {
            i: 1,
            name: Some(inm),
            qty: 1,
            enchant: 5,
            ..Default::default()
        },
    );
    let bag = fbb.create_vector(&[it]);
    let snap = p::S2cWorldSnapshot::create(
        &mut fbb,
        &p::S2cWorldSnapshotArgs {
            char: Some(ch),
            bag: Some(bag),
            ..Default::default()
        },
    );
    fbb.finish(snap, None);
    let buf = fbb.finished_data();

    let read = flatbuffers::root::<p::S2cWorldSnapshot>(buf).ok()?;
    let cn = read.char()?.name()?.to_string();
    let bn = read.bag()?.get(0).name()?.to_string();
    Some((cn, bn))
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
