//! Map drawing rules the native client must share with the desktop client:
//! the one camera view used by drawing, tap picking and the E2E report; map
//! object frames on the shared source clocks; the locked-target ring and
//! portal labels; and the map section of the E2E render report.

mod geometry;
mod ground;
mod markers;
mod motion;
mod objects;
mod report;

pub use geometry::{
    camera_follow, follow_camera, hero_draw_pos, view_geometry, ViewGeometry, PHONE_WORLD_SCALE,
};
pub use ground::{draw_ground, GroundBlocks, GroundTiles};
pub use markers::{draw_portal_label, draw_target_ring};
pub use motion::HeroMotionStats;
pub use objects::{advance_object_clocks, object_texture, MapDrawStats};
pub use report::map_report;

#[cfg(test)]
mod tests;
