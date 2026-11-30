//! Ephemeral map presentations and the level-up tip.
//!
//! `S2cMapPresentation` fans one post-commit presentation out to a map's
//! subscribers (a self-attached `KmEffect` or a `KmFallItem` weather layer);
//! `S2cLevelUp` mirrors `KmGame::RecvSpcLevel`. Neither is durable world
//! state: replaying a snapshot must not restart weather or re-show the tip.

mod level_up;
mod model;
#[cfg(test)]
mod tests;

pub use level_up::{level_up_tip, LevelUpTip, LEVEL_UP_TIP_SOUND_SOURCE};
pub use model::{MapPresentation, MapPresentationEvent, MapPresentationKind};
