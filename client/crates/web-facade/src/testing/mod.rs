//! Test-only server frames built with the generated FlatBuffers bindings.

mod assistant_frames;
mod frames;
mod hero_client;
mod hero_frames;
mod play_frames;
mod pregame_frames;

pub(crate) use assistant_frames::*;
pub(crate) use frames::{finish, friend_list, kick, login_ok, world_snapshot, SnapItemSpec};
pub(crate) use hero_client::*;
pub(crate) use hero_frames::*;
pub(crate) use play_frames::*;
pub(crate) use pregame_frames::{create_char_result, login_fail};
