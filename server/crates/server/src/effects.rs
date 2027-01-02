//! Source-ordered transient skill effects.
//!
//! The selected Windows server does not model buffs as independent generic
//! objects.  It owns 31 shared numeric `m_Effect` slots, 23 `m_StateEffect`
//! slots, and one `m_LastTimer` per learned skill.  This module keeps those
//! replacement/expiry rules explicit so overlapping skills cannot silently
//! acquire modern stacking semantics.

use crate::skills::{
    source_skill_function, SkillCatalogue, SkillLevel, SkillTemplate, SourceSkillFunction,
};
use xlqy3_shared::{
    formulas::DamageChannels,
    models::{NpcInstance, PlayerState, RuntimeEffects},
    wu_xing::WuXing,
};

mod received;

pub const VALUE_ACCURACY: usize = 2;
pub const VALUE_DODGE: usize = 3;
pub const VALUE_SUPER: usize = 4;
pub const VALUE_REBOUND_MAGIC: usize = 6;
pub const VALUE_REBOUND_ATTACK: usize = 7;
pub const VALUE_LOWER_ATTACK: usize = 8;
pub const VALUE_LOWER_DEFEND: usize = 9;
pub const VALUE_LOWER_ACCURACY: usize = 10;
pub const VALUE_LOWER_DODGE: usize = 11;
pub const VALUE_SUCK: usize = 12;
pub const VALUE_SUCK_LIFE: usize = 13;
pub const VALUE_SUCK_MANA: usize = 14;
pub const VALUE_ATTACK_WU: usize = 15;
pub const VALUE_DEFEND_WU: usize = 16;
pub const VALUE_MANA_LIFE: usize = 17;
pub const VALUE_THEW_LIFE: usize = 18;
pub const VALUE_RECOVER_LIFE: usize = 19;
pub const VALUE_RECOVER_THEW: usize = 20;
pub const VALUE_RECOVER_MANA: usize = 21;
pub const VALUE_APPEND_SPEED: usize = 22;
pub const VALUE_APPEND_FIXUP: usize = 23;
pub const VALUE_APPEND_FAINT: usize = 24;
pub const VALUE_MOVE: usize = 28;
pub const VALUE_MAGIC_ATTACK: usize = 29;
pub const VALUE_MAGIC_DEFEND: usize = 30;

pub const TIMER_SPEED: usize = 0;
pub const TIMER_SPEED_TIME: usize = 1;
pub const TIMER_FIXUP: usize = 2;
pub const TIMER_FAINT: usize = 3;
pub const TIMER_HIDE: usize = 4;
pub const TIMER_FIND_HIDE: usize = 5;
pub const TIMER_IMMUNITY: usize = 6;
pub const TIMER_NO_EXPEND: usize = 7;
pub const TIMER_NEXT_COOL: usize = 8;
pub const TIMER_COOL: usize = 9;
pub const TIMER_IMMUNITY_WU: usize = 10;
pub const TIMER_LOWER_ATTACK: usize = 11;
pub const TIMER_LOWER_DEFEND: usize = 12;
pub const TIMER_LOWER_ACCURACY: usize = 13;
pub const TIMER_LOWER_DODGE: usize = 14;
pub const TIMER_SUCK: usize = 15;
pub const TIMER_RECOVER: usize = 16;
pub const TIMER_TURN_ATTACK_WU: usize = 17;
pub const TIMER_TURN_DEFEND_WU: usize = 18;
pub const TIMER_ACCURACY: usize = 19;
pub const TIMER_DODGE: usize = 20;
pub const TIMER_MAGIC_ATTACK: usize = 21;
pub const TIMER_MAGIC_DEFEND: usize = 22;

/// How long a player is safe from a new 减速 / 定身 after one ended.
pub const CONTROL_IMMUNITY_SECONDS: i32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectivePlayerStats {
    pub attack: DamageChannels,
    pub defence: DamageChannels,
    pub accuracy: i32,
    pub dodge: i32,
    pub life_max: i32,
    pub thew_max: i32,
    pub mana_max: i32,
    pub dander_max: i32,
    pub critical_bonus: i32,
    pub attack_element: WuXing,
    pub defend_element: WuXing,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EffectTickResult {
    pub life_added: i32,
    pub thew_added: i32,
    pub mana_added: i32,
    pub inventory_changed: bool,
    pub changed: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AppliedPlayerDamage {
    pub requested: i32,
    pub life_damage: i32,
    pub mana_damage: i32,
    pub thew_damage: i32,
    pub killed: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OnHitReaction {
    pub reflected_damage: i32,
    pub life_restored: i32,
    pub mana_restored: i32,
}


mod apply;
mod stats;
mod tick;

pub use apply::{
    apply_incoming_player_skill, apply_npc_skill, apply_npc_skill_to_player, apply_player_skill,
};
#[cfg(test)]
use stats::activate_player_speed;
use stats::effect;
#[cfg(test)]
pub(crate) use stats::{apply_equipment_fetch, source_sitting_recovery};
pub(crate) use stats::{
    activate_owned_skill, age_owned_skill_from_cast_start, apply_equipment_fetch_with_maxima,
    heart_method_sitting_bonus, record_received_skill, sitting_recovery_rate, source_add_resource,
    source_turn,
};
#[cfg(test)]
pub use stats::SOURCE_WEDDING_SPEED;
pub use stats::{
    clamp_player_resources, effective_player_speed, effective_player_stats, merge_source_effect,
    refill_player_resources_to_effective_max,
};
#[cfg(test)]
pub use tick::{apply_damage_to_player, tick_player_effects};
use tick::clear_negative_effects;
pub(crate) use tick::{clear_fight_reset_effect_arrays, set_own_speed, slowed};
pub use tick::{
    apply_damage_to_player_with_maxima, apply_on_hit_reaction, clear_player_effects_on_death,
    clear_transient_effects, tick_npc_effects, tick_player_effects_with_item_catalogue,
};

#[cfg(test)]
mod tests;
