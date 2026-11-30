//! Process-wide inboxes and shared state written from platform callbacks
//! outside the ECS. Re-exported at the crate root during the migration so
//! existing `crate::NAME` call sites keep compiling.

pub(crate) mod afk;
pub(crate) mod welfare;
mod assistant_view;
mod connection;
mod debug_exports;
mod local_prediction;
#[cfg(test)]
mod local_prediction_tests;
#[cfg(test)]
mod map_presentation_tests;
mod npc_death;
pub(crate) mod npc_task_marks;
#[cfg(test)]
mod npc_death_tests;
mod pending_action;
mod placement;
#[cfg(test)]
mod player_log_tests;
#[cfg(test)]
mod pending_action_tests;
pub(crate) mod player_log;
mod queues;
mod world_store;

pub(crate) use assistant_view::*;
pub(crate) use connection::*;
pub(crate) use debug_exports::*;
pub(crate) use local_prediction::*;
pub(crate) use npc_death::*;
pub(crate) use pending_action::*;
pub(crate) use placement::begin_placement;
pub(crate) use queues::*;
pub(crate) use world_store::*;

/// `S2cKind::Other` frames with a typed screen inbox (日志, 挂机).
/// Returns whether one of them took the frame.
pub(crate) fn receive_other(kind: u8, frame: &[u8]) -> bool {
    crate::runtime::reconnect::receive_token(frame)
        || player_log::receive(kind, frame)
        || afk::receive(kind, frame)
        || welfare::receive(kind, frame)
        || npc_task_marks::receive(kind, frame)
}
