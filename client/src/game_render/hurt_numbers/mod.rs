//! Floating damage and experience numbers, as the original
//! `KmGame::RecvSpcLife`/`RecvNpcLife`/`RecvNpcDie`/`RecvSpcExp`
//! (GameClient/Src/GameMain.cpp:1250-1280, 1503-1540, 2605-2620) with
//! `KmObj::AddHurtEffect` and `KmHurtEffect` (blade2/src/KmEffect.cpp:124-187).

use bevy::prelude::Resource;

mod draw;
mod model;

pub(crate) use draw::{all_paths, draw};
pub use model::{Owner, ABOVE_FRAME_TOP};

/// The floating numbers resource.
#[derive(Resource, Default)]
pub struct HurtNumbers(pub model::HurtState);

#[cfg(test)]
mod tests;
