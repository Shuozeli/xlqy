//! combat.rs — Hit resolution for xlqy3 server.
//!
//! Formulas audited against the original server's GameMain.cpp.
//! The actual math lives in xlqy3_shared::formulas; this module wires it
//! to server types and handles drops + EXP after NPC kills.

use crate::item_ledger::causes;
use crate::world::{player_entity_id, NpcAttackKind, SharedWorld, World};
use crate::{effects, party};
use anyhow::Result;
use rand::Rng;
use rand::SeedableRng;
use std::collections::HashMap;
use xlqy3_shared::item_ledger::{self, Kind};
#[cfg(test)]
use xlqy3_shared::models::NpcTemplate;
use xlqy3_shared::{
    formulas::{
        add_exp, resolve_damage, DamageChannels, DamageInput, DamageModifiers, HitResult,
        PrimaryDamage, SkillDamage,
    },
    models::{
        ActionKind, ActionResultKind, EntityKind, EntityState, NpcInstance, NpcTargetKind,
        PlayerState, Profession, S2cMsg,
    },
};


mod kill_settlement;
mod npc_summon_hits;
mod player_npc_damage;
mod publication;
mod pvp_hits;
mod rules;

#[cfg(test)]
use npc_summon_hits::{
    resolve_effective_player_npc_hit, resolve_owned_summon_player_hit, resolve_player_npc_hit,
    resolve_player_npc_physical_hit,
};
pub(crate) use npc_summon_hits::{
    apply_owned_summon_target_hit, matches_queued_owned_attack, prepare_owned_summon_pvp_hit,
    resolve_npc_owned_entity_hit, resolve_npc_player_hit, ResolvedNpcPlayerHit,
};
pub use npc_summon_hits::process_summon_target_attack_in;
pub(crate) use player_npc_damage::{
    process_owned_summon_attack, process_reflected_npc_damage, splash,
};
pub use player_npc_damage::{process_attack, AttackResult};
#[cfg(test)]
use publication::DeferredDropRoll;
pub(crate) use publication::AttackPublication;
pub(crate) use pvp_hits::resolve_player_skill_player_hit;
pub use pvp_hits::process_pvp_basic_attack_in;
#[cfg(test)]
use rules::{
    drain_life, npc_defence_channels, player_attack_channels, source_applied_damage,
    source_drop_task_vars, source_skill_primary, source_team_activity_exp,
};
#[cfg(test)]
pub(crate) use rules::calibrated_combat_wear_life;
pub(crate) use rules::{
    apply_append_effects, apply_source_armour_wear, apply_source_weapon_wear, boss_kill_notice,
    can_damage, source_accept_physical_hit, source_guild_arena_level_gap_blocks, PvpRelation,
    SkillDamageTarget,
};

#[cfg(test)]
mod couple_earnings_tests;
#[cfg(test)]
mod death_script_tests;
#[cfg(test)]
mod drop_level_tests;
#[cfg(test)]
mod kill_settlement_lifecycle_tests;
#[cfg(test)]
mod pet_perk_tests;
#[cfg(test)]
mod pet_tank_tests;
#[cfg(test)]
mod rule_parity_tests;

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests;
