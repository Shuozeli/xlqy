//! Source NPC_MAGIC actor release tail, separate from released magic effects.

mod cancellation;
mod lifecycle;
pub(super) use cancellation::SkillCastWatch;
pub(super) use lifecycle::{begin, finish_due};

#[cfg(test)]
mod tests;
