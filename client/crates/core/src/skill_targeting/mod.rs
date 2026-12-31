//! Which target a cast sends, following the original `KmSpc::UseSkill`
//! (blade2/src/KmSpc.cpp): item, object and resource targets are dropped; a
//! skill that is neither offensive nor a capture drops monster, NPC and pet
//! targets, so heals and buffs land on the caster; a skill without a forced
//! target (目标 0) never carries a target id but keeps the aimed point.

mod quick;
mod rule;

pub use quick::{
    is_skill_lockable_actor, locked_target, source_quick_skill_aim,
    source_quick_skill_aim_with_locked,
};
pub use rule::{source_skill_aim, SkillAim};

#[cfg(test)]
mod quick_tests;
#[cfg(test)]
mod tests;
