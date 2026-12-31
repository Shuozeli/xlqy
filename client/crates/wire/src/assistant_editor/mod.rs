//! 仙侣助手 configuration editor shared by every client.
//!
//! The editor owns the local draft of the server-owned assistant
//! configuration: typed edits, validation, the save handshake (begin, control
//! result, matching broadcast) and conflict handling. Rendering and desktop
//! config-file import stay in each client.

mod activities;
mod activity;
mod basic;
mod chat;
mod filter_popup;
mod filters;
mod lifecycle;
mod medicine;
mod meditation;
mod model;
mod protection;
mod save;
mod skill_slots;
mod unsaved;
mod validation;

pub use activity::{
    ACTIVITY_COMBAT, ACTIVITY_GATHER, ACTIVITY_MINE, ACTIVITY_ORDER, ACTIVITY_PICKUP, ACTIVITY_SKIN,
};
pub use basic::BasicToggle;
pub use filter_popup::FilterPopupDraft;
pub use model::{AssistantConfigEditor, SkillPickerDraft};
pub use skill_slots::skill_slot_count;
pub use unsaved::UnsavedSettings;

#[cfg(test)]
mod save_tests;
#[cfg(test)]
mod tests;
