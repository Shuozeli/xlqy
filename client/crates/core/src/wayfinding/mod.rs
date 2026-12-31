//! The way to people, monsters and places: which words of a quest text name
//! one, where it is, and the walk there across the maps. Shared by the links
//! of the task window and the phone's 自动寻路 and 自动任务.
//!
//! Walking only: nothing here ever teleports, pays or talks to anybody unless
//! the trip was asked to open a dialogue.

pub mod hops;
pub mod links;
pub mod places;
pub mod route;
pub mod trip;
mod words;

pub use links::{Destination, LinkKind, LinkTarget, QuestText, TextRun};
pub use trip::{rest_text, Trip, TripScene, TripState, TripStep};

/// Whether the character wears a mount.
pub fn has_mount(world: &crate::WorldSnapshot) -> bool {
    let slot = i64::from(crate::EquipSlot::Mount.to_idx());
    world.equip.iter().any(|item| item.i == slot)
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod links_tests;
#[cfg(test)]
#[path = "trip_tests.rs"]
mod trip_tests;
