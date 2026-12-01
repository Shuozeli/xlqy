//! The local hero's movement and cast rules, shared by every client.
//!
//! Moved out of the Bevy client (`movement_sync`, `local_swing::quick_skill`)
//! so the desktop, the web facade (网页端) and the touch clients run one copy:
//!
//! - [`Walker`]: prediction, route and Run lifecycle state.
//! - Routes: [`request_walk_path`] (source `DoRun`, retarget without Stand),
//!   [`resolve_route`] (local `FindPath` over the static grid, else a server
//!   path request), [`apply_path_reply`].
//! - The Run: [`advance_clock`] and [`walk_step`] in whole 40 ms source
//!   ticks with waypoint checkpoints and the confirmation leash;
//!   [`apply_move_result`] reconciles a rejected step.
//! - Casting ([`cast`]): the quick-skill press decision, the local cast
//!   gate with typed refusals, cooldowns and the cast in flight, and the
//!   one-press stop/dismount-then-cast intent.
//! - Touch input: [`stick`] destinations and [`auto_target`].
//!
//! Sans-IO: packets leave as ordered [`MoveCommand`]s the caller sends.

mod aim;
mod attack_chase;
pub mod cast;
mod command;
mod control;
mod lifecycle;
mod move_result;
mod path_reply;
mod placement;
mod retarget;
mod route;
mod step;
pub mod stick;
mod ticks;
mod walker;

pub use aim::{auto_target, in_magic_window, is_hostile, AutoTarget, MAGIC_RANGE_X, MAGIC_RANGE_Y};
pub use attack_chase::{
    refused_repeat_target, RefusedAction, BASIC_ATTACK_KIND, REJECTED_RESULT, SOURCE_TRACK_X,
    SOURCE_TRACK_Y,
};
pub use command::{
    source_point, world_occupancy, EmptyWorld, MoveCommand, NavGrid, NoGrid, Outbox, RouteWorld,
};
pub use control::{interrupt_run, observe_control, refuses_run};
pub use lifecycle::{
    finish_source_run, reconcile_run_pose, report_stop_point, reported_position,
    send_move_checkpoint, stand_in_place,
};
pub use move_result::apply_move_result;
pub use path_reply::{apply_path_reply, take_route_unreachable, UNREACHABLE_NOTICE_MS};
pub use placement::apply_placement;
pub use retarget::{
    defer_local_run_destination, interact_or_request_approach, request_walk_path, stop_for_action,
    RunContext,
};
pub use route::{local_reply, request_route, resolve_route, RouteRequest};
pub use step::{walk_step, StepFrame};
pub use ticks::{advance_clock, run_ticks};
pub use walker::{
    facing_direction, source_direction_vector, LocalJump, PendingInteraction, Walker,
};

pub use glam::Vec2;

#[cfg(test)]
mod tests;
