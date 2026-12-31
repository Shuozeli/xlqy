//! Ephemeral, server-authored skill presentation events.
//!
//! These events deliberately do not belong to [`crate::world::WorldSnapshot`].
//! They are an ordered stream: a release starts a visual graph, retirement
//! ends one concrete geometry phase, and actor effects attach a one-shot
//! presentation to an actor.  Keeping them outside the durable snapshot
//! prevents periodic state synchronization from replaying or erasing VFX.
//!
//! Stage placement ports `KmMagic` (blade2/src/KmMagic.cpp): each source
//! move type decides where its SEND, MOVE and BLOW images are drawn.

mod direction;
mod geometry;
mod machine;
mod model;
mod placement;
mod stage_motion;
mod status;
pub mod vfx_halo;

pub use direction::source_magic_direction;
pub use geometry::{
    source_fall_blow_height, source_flight_ray, source_move_cosines, source_move_kind,
    SourceMoveKind, SOURCE_FALL_HEIGHT,
};
pub use machine::SkillVfxMachine;
pub use model::{
    ActorEffectLayer, SkillPresentation, SkillPresentationKind, SkillStageDeclaration,
    SkillVisualDeclaration, SkillVisualInstance, SkillVisualMotion, SkillVisualPlacement,
    SkillVisualPlayback, SkillVisualPoint, SkillVisualStage,
};
pub use stage_motion::{
    source_move_motion, source_release_blow_motion, source_retire_blow_motion, source_send_motion,
};
pub use vfx_halo::{
    vfx_quad_center, VfxHaloParams, VfxHaloPreset, VfxRenderLayer, DEFAULT_VFX_HALO_PRESET,
};

#[cfg(test)]
mod tests;
