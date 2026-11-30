//! Task-window NPC hyperlinks (source `KmTaskLog`).
mod projection;

pub use projection::{project_task_npc_links, TaskNpcLink};

#[cfg(test)]
mod tests;
