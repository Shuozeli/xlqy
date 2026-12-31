//! Process-wide inboxes and shared state written from platform callbacks
//! outside the ECS. Re-exported at the crate root during the migration so
//! existing `crate::NAME` call sites keep compiling.

pub(crate) mod afk;
pub(crate) mod diag_log;
pub(crate) mod feedback;
pub(crate) mod mailbox;
pub(crate) mod v3;
pub(crate) mod welfare;
mod assistant_resume;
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
pub(crate) mod stage_clear;
mod queues;
mod world_store;

pub(crate) use assistant_resume::{assistant_answered, follow_session, press_assistant};
pub(crate) use assistant_view::*;
pub(crate) use connection::*;
pub(crate) use debug_exports::*;
pub(crate) use local_prediction::*;
pub(crate) use npc_death::*;
pub(crate) use pending_action::*;
pub(crate) use placement::begin_placement;
pub(crate) use queues::*;
pub(crate) use world_store::*;

fn receive_v3(kind: u8, frame: &[u8]) -> bool {
    if !v3::receive(kind, frame) {
        return false;
    }
    if let Some(state) = v3::latest() {
        if let Some(world) = FBS_WORLD.lock().unwrap().as_mut() {
            world
                .char
                .active_title
                .clone_from(&state.equipped_title_name);
            world.char.active_title_tier = state.equipped_title_tier;
            FBS_WORLD_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    true
}

/// `S2cKind::Other` frames with a typed screen inbox (日志, 挂机, 福利, 邮箱,
/// 过关特效).
/// Returns whether one of them took the frame.
pub(crate) fn receive_other(kind: u8, frame: &[u8]) -> bool {
    crate::runtime::reconnect::receive_token(frame)
        || diag_log::receive(kind, frame)
        || player_log::receive(kind, frame)
        || afk::receive(kind, frame)
        || welfare::receive(kind, frame)
        || mailbox::receive(kind, frame)
        || feedback::receive(kind, frame)
        || receive_v3(kind, frame)
        || stage_clear::receive(kind, frame)
        || npc_task_marks::receive(kind, frame)
}

/// A new session: drop what the typed screen inboxes queued for the previous
/// one (each also forgets that session's state, e.g. its 邮箱 or fireworks).
pub(crate) fn reset_screen_inboxes() {
    diag_log::reset();
    player_log::reset();
    afk::reset();
    welfare::reset();
    mailbox::reset();
    feedback::reset();
    v3::reset();
    stage_clear::reset();
    npc_task_marks::reset();
}
