//! Local owner navigation shared by every client: the graphical Bevy walker
//! and the text web client (网页端) use the same source movement rules.
//!
//! - [`interaction`]: per-action rectangular reach and blocked-target
//!   approach candidates (source `DoWithObject`).
//! - [`path_reply`]: what an authoritative path reply means for the route.
//! - [`route_frame`]: one frame of Run prediction in whole 40 ms ticks with
//!   the confirmation leash.
//! - [`navigator`]: a sans-IO route follower for clients without a Bevy
//!   world (text navigation: 前往 an NPC, a portal, a point).
//! - [`portal_route`]: cross-map routes through the static portal table.
//! - [`source_path`]: client-side source `FindPath` over the static grid.

pub mod interaction;
pub mod navigator;
pub mod path_reply;
pub mod portal_route;
pub mod route_frame;
pub mod source_path;
mod run_destination;
mod snapshot_policy;

/// World pixels `(x, y)`.
pub type NavPoint = (f32, f32);

pub use interaction::{
    pending_action_in_range, source_interaction_retry_candidates, source_path_interaction_approach,
    source_unrouted_action_in_reach,
};
pub use navigator::{NavCommand, NavFailure, NavPhase, Navigator, PendingAction};
pub use portal_route::{PortalGraph, PortalLink};
pub use path_reply::{plan_path_reply, PathReplyContext, PathReplyPlan};
pub use route_frame::{advance_route_frame, distance, RouteFrame, RouteFrameInput, MOVE_LEASH};
pub use run_destination::source_run_destination;
pub use snapshot_policy::should_apply_world_snapshot;

#[cfg(test)]
mod path_reply_tests;
#[cfg(test)]
mod route_frame_tests;
#[cfg(test)]
mod run_destination_tests;
