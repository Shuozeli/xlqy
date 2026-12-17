pub(crate) mod config_file;
pub(crate) mod config_import;
mod lifecycle;
pub(crate) mod statistics;
mod status;
pub mod ui;

pub use xlqy_wire::assistant_editor::{
    skill_slot_count, AssistantConfigEditor, ACTIVITY_COMBAT, ACTIVITY_GATHER, ACTIVITY_MINE,
};
// Only the config-file codec (web and phone builds, tests) names these two.
#[cfg(any(target_arch = "wasm32", test, feature = "godot_host"))]
pub use xlqy_wire::assistant_editor::{ACTIVITY_PICKUP, ACTIVITY_SKIN};
pub use status::{AssistantPhase, AssistantServerStatus};

#[cfg(test)]
mod skill_command_tests;
