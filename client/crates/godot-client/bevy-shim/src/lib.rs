//! Zero-weight type aliases (`glam::Vec2`, `std::time::Instant`) allowing
//! shared pure-Rust client modules (`commands.rs`, `snapshot.rs`, `runtime`,
//! `path_correlation`) to compile inside `xlqy-godot` without Bevy ECS.

pub mod math {
    pub use glam::Vec2;
}

pub mod prelude {
    pub use glam::Vec2;
}

pub mod platform {
    pub mod time {
        pub use std::time::Instant;
    }
}
