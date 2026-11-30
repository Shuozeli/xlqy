//! Original Assistant.cpp task table and cached map-NPC list.
mod model;
mod projection;
mod snapshot;
mod update;
pub use model::*;
pub use projection::{project_tasks, TaskPageView, TaskRowView};
pub use snapshot::retain_completion_counts;
pub use update::{observe_map, update_tasks};
#[cfg(test)]
mod tests;
