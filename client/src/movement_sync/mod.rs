mod attack_chase;
mod camera;
#[cfg(test)]
mod camera_tests;
#[cfg(test)]
mod camera_follow_tests;
mod direction;
mod jump;
mod local_pose;
mod local_route;
#[cfg(test)]
mod local_route_tests;
mod map_grid;
#[cfg(test)]
mod map_grid_tests;
#[cfg(test)]
mod mounted_motion_tests;
pub(crate) mod motion_frame;
mod move_result;
mod path_reply;
mod path_request;
pub(crate) mod peer_manual_path;
mod plugin;
mod route_ticks;
mod run_lifecycle;
mod run_speed;
mod walk_system;
mod walker;
pub(crate) mod world_view;

pub(crate) use camera::camera_system;
pub(crate) use direction::{render_direction, source_direction_vector};
pub use xlqy_core::navigation::{
    pending_action_in_range, should_apply_world_snapshot, source_path_interaction_approach,
};
pub(crate) use jump::{draw_position as jump_draw_position, wants_jump, LocalJump};
pub(crate) use local_pose::reconcile_run_pose;
pub(crate) use local_route::{request_route, resolve_route, RouteRequest};
pub(crate) use map_grid::MapGrid;
pub(crate) use move_result::apply_move_result;
pub(crate) use path_reply::apply_path_reply;
pub(crate) use path_request::{
    defer_local_run_destination, interact_or_request_approach, request_walk_path,
    stop_for_action,
};
pub(crate) use plugin::MovementPlugin;
pub(crate) use run_lifecycle::{
    finish_source_run, report_stop_point, reported_position, send_move_checkpoint, stand_in_place,
};
pub(crate) use run_speed::{current_run_speed, local_run_speed};
pub(crate) use walk_system::walk_system;
pub(crate) use walker::Walker;
pub(crate) use world_view::WorldView;
