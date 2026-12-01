//! xlqy3-shared — shared types, codec, and game formulas.
//!
//! Everything derived from the docs; no xlqy2 code.

pub mod assistant_chat;
pub mod assistant_escape;
pub mod assistant_medicine;
pub mod assistant_meditation;
pub mod assistant_statistics;
pub mod catalogue_asset;
pub mod chat_channel;
mod companion_commands;
pub mod encode;
pub mod equipment_inlay;
pub mod equipment_progression;
pub mod equipment_recycle;
pub mod equipment_refine;
pub mod equipment_upgrade;

/// Login protocol version (source `m_CheckCode`): the server refuses a login
/// carrying any other value with 客户端版本已经过期，请更新客户端. The client
/// copy is `xlqy_wire::LOGIN_VERSION`; bump both together.
pub const LOGIN_VERSION: u32 = 1;
pub mod afk;
pub mod formulas;
pub mod goals;
pub mod i18n;
pub mod jump;
pub mod mailbox;
pub mod latency;
pub mod resume;
pub mod stage_clear;
pub mod map_key;
pub mod models;
pub mod mount_appearance;
pub mod npc_task_marks;
pub mod pet_mount;
pub mod player_log;
pub mod tower;
pub mod welfare;
pub mod wu_xing;

/// codec is only needed on native targets (uses tokio::io).
#[cfg(not(target_arch = "wasm32"))]
pub mod codec;

/// FlatBuffers-generated protocol types.
/// Generated at compile time by build.rs running flatc on schema/protocol/*.fbs.
///
/// wrapper.fbs includes the complete protocol graph used by the server, so one
/// generated module is sufficient.
pub mod proto {
    /// Protocol messages, snapshots, unions, and their shared types.
    pub mod wrapper {
        include!(concat!(env!("OUT_DIR"), "/wrapper_generated.rs"));
        pub use xlqy_3 as xlqy3;
    }
}
