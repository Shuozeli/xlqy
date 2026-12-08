//! Zero-weight type aliases (`glam::Vec2`, `glam::IVec2`, `std::time::Instant`)
//! allowing shared pure-Rust client modules (`commands.rs`, `snapshot.rs`,
//! `runtime`, `path_correlation`, `game_render/map/object_clock.rs`) to compile
//! inside `xlqy-godot` without Bevy ECS.

pub mod math {
    pub use glam::{IVec2, Vec2};
}

pub mod prelude {
    pub use glam::{IVec2, Vec2};
}

pub mod platform {
    pub mod time {
        pub use std::time::Instant;
    }
}
