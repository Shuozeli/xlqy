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

/// The actor an offensive player skill (or attack) is aimed at or sweeps over.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SkillDamageTarget<'a> {
    Npc(&'a NpcInstance),
    Player {
        victim: &'a PlayerState,
        relation: PvpRelation<'a>,
    },
}

/// The world facts `IsCanPk` reads beside the two players: the victim map's
/// PK mode (`KsMap::m_PkMode`), the shared-team check, and the configured
/// `GameServer.ini` switches.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PvpRelation<'a> {
    pub map_pk_mode: u8,
    pub same_party: bool,
    pub rules: &'a crate::social::PkRules,
}

impl World {
    /// The `IsCanPk` relation between two online players on `map_id`.
    pub(crate) fn pvp_relation(&self, map_id: &str, first: &str, second: &str) -> PvpRelation<'_> {
        PvpRelation {
            map_pk_mode: self.maps.get(map_id).map_or(1, |map| map.pk_mode),
            same_party: self.players_share_party(first, second),
            rules: &self.data.pk_rules,
        }
    }

    /// `combat::can_damage` for a player attacker against a player victim
    /// on the victim's map.
    pub(crate) fn player_can_damage_player(
        &self,
        attacker: &PlayerState,
        victim: &PlayerState,
    ) -> bool {
        can_damage(
            attacker,
            SkillDamageTarget::Player {
                victim,
                relation: self.pvp_relation(&victim.map, &victim.name, &attacker.name),
            },
        )
    }
}

/// The single decision of whether a player's offensive skill may damage
/// `target`.
///
/// The original lets a single-target skill be cast at any living actor:
/// `KmSpc::UseSkill` (blade2/src/KmSpc.cpp:287-338) only drops item, object
/// and resource targets (and NPC targets of non-attack functions) and then
/// issues `DoCommand(NPC_MAGIC)`; `RecvSpcMagic` (GameServer
/// GameMain.cpp:1859-1965) charges the cost, starts the cooldown and
/// broadcasts the cast without looking at the target's relation. Whether the
/// cast hurts anybody is decided per victim: only hostile monsters take
/// damage (`KmNpc::DoWithObject`, blade2/src/KmNpc.cpp:1209-1214 attacks
/// `ACT_PASS`/`ACT_INIT` only), a talk NPC never does, and another player only
/// under `IsCanPk` (`SpcPkMpc`, GameMain.cpp:20685-20698).
///
/// For a player victim this is the whole `SpcBeAttackByMpc` front gate
/// (GameMain.cpp:4957-4980), in source order: either side GM-hidden →
/// `IsCanPk` (team first, then mutual 切磋 anywhere, then the map rule with
/// 仇杀/red-name, level 30, guild and partner guards, and the arena rules) →
/// victim dead or attacker without life → 护身符. Basic attacks, skills,
/// summons, pets and rebounds all pass through here; a refused hit simply
/// does no damage, so a skill aimed at a friendly player still casts.
pub(crate) fn can_damage(attacker: &PlayerState, target: SkillDamageTarget<'_>) -> bool {
    match target {
        // `RecvNpcBeAttack`/`RecvNpcBeMagic` refuse an ACT_TALK NPC
        // (GameMain.cpp:4324-4326, 4421-4423) and `KmNpcList::OnAttack`/
        // `OnMagic` report only ACT_PASS/ACT_INIT (KmNpcList.cpp:94-120), so
        // a monster a script left talking, or a pickup/resource 行为, is never
        // damaged. (Unspecified is the remake's synthesized-monster default.)
        SkillDamageTarget::Npc(npc) => {
            use xlqy3_shared::models::EntityInteraction;
            npc.entity_kind == EntityKind::Enemy
                && !matches!(
                    npc.interaction,
                    EntityInteraction::Talk
                        | EntityInteraction::Item
                        | EntityInteraction::Dig
                        | EntityInteraction::Gather
                )
                && npc.is_alive()
                && npc.state != EntityState::Dead
        }
        SkillDamageTarget::Player { victim, relation } => {
            !crate::source_flags::active(attacker, crate::source_flags::HIDE)
                && !crate::source_flags::active(victim, crate::source_flags::HIDE)
                && crate::social::can_pk(
                    victim,
                    attacker,
                    relation.map_pk_mode,
                    relation.rules,
                    relation.same_party,
                )
                && !victim.dead
                && victim.life > 0
                && attacker.life > 0
                && !crate::social::protected_by_charm(
                    victim,
                    attacker,
                    relation.map_pk_mode,
                    relation.rules,
                )
        }
    }
}

#[cfg(test)]
fn player_attack_channels(player: &PlayerState) -> DamageChannels {
    DamageChannels {
        physical: player.phys_atk,
        magical: player.magic_atk,
        fire: player.fire_atk,
        lightning: player.lightning_atk,
        ice: player.ice_atk,
        poison: player.poison_atk,
    }
}

#[cfg(test)]
fn npc_defence_channels(target: &NpcTemplate) -> DamageChannels {
    DamageChannels {
        physical: target.phys_def,
        magical: target.magic_def,
        fire: target.fire_def,
        lightning: target.lightning_def,
        ice: target.ice_def,
        poison: target.poison_def,
    }
}

fn npc_attack_channels(npc: &NpcInstance) -> DamageChannels {
    DamageChannels {
        physical: npc.template.phys_atk + npc.effects.values[effects::VALUE_LOWER_ATTACK],
        magical: npc.template.magic_atk + npc.effects.values[effects::VALUE_MAGIC_ATTACK],
        fire: npc.template.fire_atk,
        lightning: npc.template.lightning_atk,
        ice: npc.template.ice_atk,
        poison: npc.template.poison_atk,
    }
}

fn source_skill_id(file: &str) -> String {
    // `\skill\新增\...` and `\Skill\...` name one Windows directory.
    crate::world::npc_magic_presentation::npc_magic_skill_id(file)
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedNpcPlayerHit {
    pub hit: HitResult,
    pub skill: Option<(crate::skills::SkillTemplate, crate::skills::SkillLevel)>,
    pub impact_range: i32,
}

/// Resolve `GetAttackLife(Npc, Spc)` / `GetMagicLife(Npc, Spc, Skill)` at
/// delayed impact time. Unknown or presentation-only magic files retain the
/// source `SpcBeAttackByNpc` one-point minimum rather than receiving an
/// invented damage definition.
pub(crate) fn resolve_npc_player_hit(
    npc: &NpcInstance,
    player: &PlayerState,
    catalogue: &crate::skills::SkillCatalogue,
    attack_kind: NpcAttackKind,
    ability: &str,
    rng: &mut impl Rng,
) -> ResolvedNpcPlayerHit {
    let defender = effects::effective_player_stats(player, catalogue);
    let skill = if attack_kind == NpcAttackKind::Magic {
        let id = source_skill_id(ability);
        catalogue.get_by_id(&id).map(|template| {
            let level = crate::skills::npc_magic_runtime_level(template, npc.template.magic_level);
            (template.clone(), level)
        })
    } else {
        None
    };
    let impact_range = skill
        .as_ref()
        .map_or(64, |(template, _)| template.attack_range);

    let mut hit = match (attack_kind, skill.as_ref()) {
        (NpcAttackKind::Magic, Some((template, level))) if template.func == "3" => {
            let attack = level.attack.clone().unwrap_or_default();
            resolve_damage(
                DamageInput {
                    attacker_attack: npc_attack_channels(npc),
                    defender_defence: defender.defence,
                    skill: Some(SkillDamage {
                        attack: DamageChannels {
                            physical: attack.phys,
                            magical: attack.magic,
                            fire: attack.fire,
                            lightning: attack.lightning,
                            ice: attack.ice,
                            poison: attack.poison,
                        },
                        percent: level.percent == 1,
                    }),
                    primary: PrimaryDamage::Magical,
                    accuracy: npc.template.accuracy
                        + npc.effects.values[effects::VALUE_LOWER_ACCURACY]
                        + npc.effects.values[effects::VALUE_ACCURACY],
                    dodge: defender.dodge,
                    attacker_level: npc.template.level,
                    defender_level: player.level,
                    defender_life_max: defender.life_max,
                    attacker_element: npc.element,
                    defender_element: defender.defend_element,
                    modifiers: DamageModifiers {
                        // C++ AddSpcDander only sets EFFECT_ATTACK; EFFECT_DEFEND is never set.
                        defender_rage: false,
                        attack_immunity: player.effects.timers[effects::TIMER_IMMUNITY] > 0,
                        wu_immunity: player.effects.timers[effects::TIMER_IMMUNITY_WU] > 0,
                        shield: player.effects.values[effects::VALUE_SUCK],
                        attack_wu_bonus: npc.effects.values[effects::VALUE_ATTACK_WU],
                        defend_wu_bonus: player.effects.values[effects::VALUE_DEFEND_WU],
                        ..DamageModifiers::default()
                    },
                },
                rng,
            )
        }
        (NpcAttackKind::Magic, Some((template, level))) if template.func == "6" => HitResult {
            damage: level
                .stat_bonus
                .bonus_life
                .max(1)
                .min(defender.life_max.max(1)),
            is_miss: false,
            is_crit: false,
            element: npc.element,
            element_bonus: false,
            shield_remaining: player.effects.values[effects::VALUE_SUCK].max(0),
        },
        (NpcAttackKind::Magic, _) => HitResult {
            damage: 1,
            is_miss: false,
            is_crit: false,
            element: npc.element,
            element_bonus: false,
            shield_remaining: player.effects.values[effects::VALUE_SUCK].max(0),
        },
        (NpcAttackKind::Physical, _) => resolve_damage(
            DamageInput {
                attacker_attack: npc_attack_channels(npc),
                defender_defence: defender.defence,
                skill: None,
                primary: PrimaryDamage::Physical,
                accuracy: npc.template.accuracy
                    + npc.effects.values[effects::VALUE_LOWER_ACCURACY]
                    + npc.effects.values[effects::VALUE_ACCURACY],
                dodge: defender.dodge,
                attacker_level: npc.template.level,
                defender_level: player.level,
                defender_life_max: defender.life_max,
                attacker_element: npc.element,
                defender_element: defender.defend_element,
                modifiers: DamageModifiers {
                    // C++ AddSpcDander only sets EFFECT_ATTACK; EFFECT_DEFEND is never set.
                    defender_rage: false,
                    attack_immunity: player.effects.timers[effects::TIMER_IMMUNITY] > 0,
                    wu_immunity: player.effects.timers[effects::TIMER_IMMUNITY_WU] > 0,
                    shield: player.effects.values[effects::VALUE_SUCK],
                    attack_wu_bonus: npc.effects.values[effects::VALUE_ATTACK_WU],
                    defend_wu_bonus: player.effects.values[effects::VALUE_DEFEND_WU],
                    ..DamageModifiers::default()
                },
            },
            rng,
        ),
    };

    // XLQY 3.0 map difficulty pressure: under-geared players venturing into far higher-tier
    // Central China / Abyss maps take sharply amplified damage so they cannot casually farm there.
    let (_, incoming_mult) = crate::v3_service::map_underpower_multipliers(player, defender);
    if incoming_mult > 1.001 && hit.damage > 0 {
        hit.damage = ((hit.damage as f64) * incoming_mult)
            .round()
            .clamp(1.0, defender.life_max.max(1) as f64) as i32;
    }
    hit.damage = player.perks.reduce(hit.damage);

    ResolvedNpcPlayerHit {
        hit,
        skill,
        impact_range,
    }
}

/// Resolve the selected server's `GetAttackLife/GetMagicLife(Npc, Summon)`
/// path against a transient pet/summon instance.
///
/// These entities use the same six-channel NPC stat layout as monsters, not
/// the owner's derived player defence. Keeping this separate from
/// `resolve_npc_player_hit` prevents owner equipment, rage, or current life
/// from leaking into an owned entity's hit result.
pub(crate) fn resolve_npc_owned_entity_hit(
    npc: &NpcInstance,
    target: &NpcInstance,
    catalogue: &crate::skills::SkillCatalogue,
    attack_kind: NpcAttackKind,
    ability: &str,
    rng: &mut impl Rng,
) -> ResolvedNpcPlayerHit {
    let skill = if attack_kind == NpcAttackKind::Magic {
        let id = source_skill_id(ability);
        catalogue.get_by_id(&id).map(|template| {
            let level = crate::skills::npc_magic_runtime_level(template, npc.template.magic_level);
            (template.clone(), level)
        })
    } else {
        None
    };
    let impact_range = skill
        .as_ref()
        .map_or(64, |(template, _)| template.attack_range);
    let input = |primary, skill| DamageInput {
        attacker_attack: npc_attack_channels(npc),
        defender_defence: npc_effective_defence(target),
        skill,
        primary,
        accuracy: npc.template.accuracy
            + npc.effects.values[effects::VALUE_LOWER_ACCURACY]
            + npc.effects.values[effects::VALUE_ACCURACY],
        dodge: target.template.dodge
            + target.effects.values[effects::VALUE_LOWER_DODGE]
            + target.effects.values[effects::VALUE_DODGE],
        attacker_level: npc.template.level,
        defender_level: target.template.level,
        defender_life_max: target.template.life_max,
        attacker_element: npc.element,
        defender_element: target.element,
        modifiers: DamageModifiers {
            attack_immunity: target.effects.timers[effects::TIMER_IMMUNITY] > 0,
            wu_immunity: target.effects.timers[effects::TIMER_IMMUNITY_WU] > 0,
            shield: target.effects.values[effects::VALUE_SUCK],
            attack_wu_bonus: npc.effects.values[effects::VALUE_ATTACK_WU],
            defend_wu_bonus: target.effects.values[effects::VALUE_DEFEND_WU],
            ..DamageModifiers::default()
        },
    };

    let hit = match (attack_kind, skill.as_ref()) {
        (NpcAttackKind::Magic, Some((template, level))) if template.func == "3" => {
            let attack = level.attack.clone().unwrap_or_default();
            resolve_damage(
                input(
                    PrimaryDamage::Magical,
                    Some(SkillDamage {
                        attack: DamageChannels {
                            physical: attack.phys,
                            magical: attack.magic,
                            fire: attack.fire,
                            lightning: attack.lightning,
                            ice: attack.ice,
                            poison: attack.poison,
                        },
                        percent: level.percent == 1,
                    }),
                ),
                rng,
            )
        }
        (NpcAttackKind::Magic, Some((template, level))) if template.func == "6" => HitResult {
            damage: level
                .stat_bonus
                .bonus_life
                .max(1)
                .min(target.template.life_max.max(1)),
            is_miss: false,
            is_crit: false,
            element: npc.element,
            element_bonus: false,
            shield_remaining: target.effects.values[effects::VALUE_SUCK].max(0),
        },
        (NpcAttackKind::Magic, _) => HitResult {
            damage: 1,
            is_miss: false,
            is_crit: false,
            element: npc.element,
            element_bonus: false,
            shield_remaining: target.effects.values[effects::VALUE_SUCK].max(0),
        },
        (NpcAttackKind::Physical, _) => resolve_damage(input(PrimaryDamage::Physical, None), rng),
    };

    ResolvedNpcPlayerHit {
        hit,
        skill,
        impact_range,
    }
}

fn source_skill_primary(profession: Profession) -> PrimaryDamage {
    // Original m_Profession is 0=释家, 1=儒家, 2=道家. The web enum reserves
    // zero for an unset character, so compare semantic values, not raw bytes.
    match profession {
        Profession::Buddhist | Profession::None => PrimaryDamage::Physical,
        Profession::Scholar | Profession::Taoist => PrimaryDamage::Magical,
    }
}

#[cfg(test)]
fn resolve_player_npc_hit(
    player: &PlayerState,
    target: &NpcTemplate,
    primary: PrimaryDamage,
    skill: Option<SkillDamage>,
    rng: &mut impl Rng,
) -> HitResult {
    resolve_damage(
        DamageInput {
            attacker_attack: player_attack_channels(player),
            defender_defence: npc_defence_channels(target),
            skill,
            primary,
            accuracy: player.accuracy,
            dodge: target.dodge,
            attacker_level: player.level,
            defender_level: target.level,
            defender_life_max: target.life_max,
            attacker_element: player.wu_xing_atk,
            defender_element: target.element,
            modifiers: DamageModifiers::default(),
        },
        rng,
    )
}

fn npc_effective_defence(target: &NpcInstance) -> DamageChannels {
    DamageChannels {
        physical: target.template.phys_def + target.effects.values[effects::VALUE_LOWER_DEFEND],
        magical: target.template.magic_def + target.effects.values[effects::VALUE_MAGIC_DEFEND],
        fire: target.template.fire_def,
        lightning: target.template.lightning_def,
        ice: target.template.ice_def,
        poison: target.template.poison_def,
    }
}

fn resolve_effective_player_npc_hit(
    player: &PlayerState,
    attacker: effects::EffectivePlayerStats,
    target: &NpcInstance,
    primary: PrimaryDamage,
    skill: Option<SkillDamage>,
    rng: &mut impl Rng,
) -> HitResult {
    let mut hit = resolve_damage(
        DamageInput {
            attacker_attack: attacker.attack,
            defender_defence: npc_effective_defence(target),
            skill,
            primary,
            accuracy: attacker.accuracy,
            dodge: target.template.dodge
                + target.effects.values[effects::VALUE_LOWER_DODGE]
                + target.effects.values[effects::VALUE_DODGE],
            attacker_level: player.level,
            defender_level: target.template.level,
            defender_life_max: target.template.life_max,
            attacker_element: attacker.attack_element,
            defender_element: target.element,
            modifiers: DamageModifiers {
                attacker_rage: attacker.dander_max > 0 && player.dander >= attacker.dander_max,
                critical_bonus: attacker.critical_bonus,
                attack_immunity: target.effects.timers[effects::TIMER_IMMUNITY] > 0,
                wu_immunity: target.effects.timers[effects::TIMER_IMMUNITY_WU] > 0,
                shield: target.effects.values[effects::VALUE_SUCK],
                attack_wu_bonus: player.effects.values[effects::VALUE_ATTACK_WU],
                defend_wu_bonus: target.effects.values[effects::VALUE_DEFEND_WU],
                ..DamageModifiers::default()
            },
        },
        rng,
    );
    let (outgoing_mult, _) = crate::v3_service::map_underpower_multipliers(player, attacker);
    if outgoing_mult < 0.999 && hit.damage > 1 {
        hit.damage = ((hit.damage as f64) * outgoing_mult)
            .round()
            .clamp(1.0, target.template.life_max.max(1) as f64) as i32;
    }
    hit
}

fn resolve_owned_summon_npc_hit(
    owner: &PlayerState,
    summon: &NpcInstance,
    target: &NpcInstance,
    critical_bonus: i32,
    rng: &mut impl Rng,
) -> HitResult {
    let mut hit = resolve_damage(
        DamageInput {
            attacker_attack: npc_attack_channels(summon),
            defender_defence: npc_effective_defence(target),
            skill: None,
            primary: PrimaryDamage::Physical,
            accuracy: summon.template.accuracy
                + summon.effects.values[effects::VALUE_LOWER_ACCURACY]
                + summon.effects.values[effects::VALUE_ACCURACY],
            dodge: target.template.dodge
                + target.effects.values[effects::VALUE_LOWER_DODGE]
                + target.effects.values[effects::VALUE_DODGE],
            attacker_level: summon.template.level,
            defender_level: target.template.level,
            defender_life_max: target.template.life_max,
            attacker_element: summon.element,
            defender_element: target.element,
            modifiers: DamageModifiers {
                attack_immunity: target.effects.timers[effects::TIMER_IMMUNITY] > 0,
                wu_immunity: target.effects.timers[effects::TIMER_IMMUNITY_WU] > 0,
                shield: target.effects.values[effects::VALUE_SUCK],
                critical_bonus,
                attack_wu_bonus: summon.effects.values[effects::VALUE_ATTACK_WU],
                defend_wu_bonus: target.effects.values[effects::VALUE_DEFEND_WU],
                ..DamageModifiers::default()
            },
        },
        rng,
    );
    hit.damage = crate::source_flags::player_damage(owner, hit.damage);
    hit
}

fn resolve_owned_summon_player_hit(
    owner: &PlayerState,
    summon: &NpcInstance,
    target: &PlayerState,
    catalogue: &crate::skills::SkillCatalogue,
    rng: &mut impl Rng,
) -> HitResult {
    let defender = effects::effective_player_stats(target, catalogue);
    let mut hit = resolve_damage(
        DamageInput {
            attacker_attack: npc_attack_channels(summon),
            defender_defence: defender.defence,
            skill: None,
            primary: PrimaryDamage::Physical,
            accuracy: summon.template.accuracy
                + summon.effects.values[effects::VALUE_LOWER_ACCURACY]
                + summon.effects.values[effects::VALUE_ACCURACY],
            dodge: defender.dodge,
            attacker_level: summon.template.level,
            defender_level: target.level,
            defender_life_max: defender.life_max,
            attacker_element: summon.element,
            defender_element: defender.defend_element,
            modifiers: DamageModifiers {
                // C++ AddSpcDander only sets EFFECT_ATTACK; EFFECT_DEFEND is never set.
                defender_rage: false,
                attack_immunity: target.effects.timers[effects::TIMER_IMMUNITY] > 0,
                wu_immunity: target.effects.timers[effects::TIMER_IMMUNITY_WU] > 0,
                shield: target.effects.values[effects::VALUE_SUCK],
                attack_wu_bonus: summon.effects.values[effects::VALUE_ATTACK_WU],
                defend_wu_bonus: target.effects.values[effects::VALUE_DEFEND_WU],
                ..DamageModifiers::default()
            },
        },
        rng,
    );
    hit.damage = target
        .perks
        .reduce(crate::source_flags::player_damage(owner, hit.damage));
    hit
}

/// Validate the actor side of a private attack event that the authoritative
/// world has already emitted. The one-second AI pass resets an old Attack pose
/// to Stand before choosing the next action, while the owning session settles
/// the queued event asynchronously. The retained target is authoritative for
/// that handoff; requiring the presentation pose to still be Attack can erase
/// a valid hit solely because the next AI pass ran first.
pub(crate) fn matches_queued_owned_attack(
    summon: &NpcInstance,
    owner_name: &str,
    target_id: &str,
) -> bool {
    matches!(summon.entity_kind, EntityKind::Pet | EntityKind::Summon)
        && summon.owner_name == owner_name
        && summon.is_alive()
        && matches!(summon.state, EntityState::Attack | EntityState::Stand)
        && summon.owned_target_id == target_id
}

/// Resolve the selected client's summon-to-player physical report in one
/// world job. The summon supplies combat stats and the
/// visible actor identity; its owner supplies every `IsCanPk` relation and all
/// criminal/reward attribution, exactly as `SpcBeAttackByMpc` does.
pub(crate) fn prepare_owned_summon_pvp_hit(
    world: &World,
    attack: &crate::world::OwnedSummonAttack,
) -> Option<crate::world::PvpHit> {
    if attack.target_kind != EntityKind::Player
        || attack.target_player.is_empty()
        || attack.target_id != player_entity_id(&attack.target_player)
    {
        return None;
    }
    let owner = world
        .online
        .get(&attack.owner_name)
        .filter(|owner| owner.map == attack.map_id && !owner.dead && owner.life > 0)?;
    let target = world
        .online
        .get(&attack.target_player)
        .filter(|target| target.map == attack.map_id)?;
    let map = world.maps.get(&attack.map_id)?;
    // Pets and summons hit through their owner (`GS:12773-12780`).
    if !world.player_can_damage_player(owner, target) {
        return None;
    }
    let summon = map
        .find_npc(&attack.summon_id)
        .filter(|summon| matches_queued_owned_attack(summon, &owner.name, &attack.target_id))?;
    if summon.x.abs_diff(target.x) > crate::world::SOURCE_OWNED_ATTACK_X
        || summon.y.abs_diff(target.y) > crate::world::SOURCE_OWNED_ATTACK_Y
        || !world.data.passability.is_segment_passable(
            &attack.map_id,
            summon.x,
            summon.y,
            target.x,
            target.y,
            summon.template.flying,
        )
    {
        return None;
    }

    let mut rng = rand::rngs::SmallRng::from_entropy();
    let mut hit =
        resolve_owned_summon_player_hit(owner, summon, target, &world.data.skills, &mut rng);
    if summon.entity_kind == EntityKind::Pet {
        let life_max = effects::effective_player_stats(target, &world.data.skills).life_max;
        let shield = target.effects.values[effects::VALUE_SUCK];
        world.pet_rules.against_player(&mut hit, shield, life_max);
    }
    Some(crate::world::PvpHit {
        target_player: target.name.clone(),
        attacker_name: owner.name.clone(),
        attacker_entity_id: summon.id.clone(),
        map_id: attack.map_id.clone(),
        action_kind: ActionKind::BasicAttack,
        ability: xlqy3_shared::tr!("普通攻击").into(),
        attacker_x: summon.x,
        attacker_y: summon.y,
        direction: crate::movement::source_direction_from_vector(
            i32::from(target.x) - i32::from(summon.x),
            i32::from(target.y) - i32::from(summon.y),
        ),
        damage: hit.damage,
        shield_remaining: hit.shield_remaining,
        critical: hit.is_crit,
        is_miss: hit.is_miss,
        element: hit.element,
        source: crate::world::PvpHitSource::Owned,
    })
}

/// Apply one summon-to-summon physical hit through both character owners'
/// `IsCanPk` relationship.
///
/// The selected server's `SummonBeAttackByMpc` changes only the transient
/// victim slot. It deliberately grants no player-kill reward and does not
/// apply the attacking owner's double-damage flag.
pub(crate) fn apply_owned_summon_target_hit(
    world: &mut World,
    attack: &crate::world::OwnedSummonAttack,
) -> bool {
    if attack.target_kind != EntityKind::Summon
        || attack.target_player.is_empty()
        || attack.owner_name == attack.target_player
    {
        return false;
    }
    let Some(owner) = world.online.get(&attack.owner_name).cloned() else {
        return false;
    };
    let Some(target_owner) = world.online.get(&attack.target_player).cloned() else {
        return false;
    };
    if owner.map != attack.map_id || target_owner.map != attack.map_id {
        return false;
    }
    let Some(map) = world.maps.get(&attack.map_id) else {
        return false;
    };
    let same_party = world.players_share_party(&owner.name, &target_owner.name);
    if !crate::social::can_pk(
        &target_owner,
        &owner,
        map.pk_mode,
        &world.data.pk_rules,
        same_party,
    ) {
        return false;
    }
    let Some(attacker) = map
        .find_npc(&attack.summon_id)
        .filter(|summon| matches_queued_owned_attack(summon, &owner.name, &attack.target_id))
        .cloned()
    else {
        return false;
    };
    let Some(target_before) = map
        .find_npc(&attack.target_id)
        .filter(|summon| {
            summon.entity_kind == EntityKind::Summon
                && summon.owner_name == target_owner.name
                && summon.is_alive()
        })
        .cloned()
    else {
        return false;
    };
    if attacker.x.abs_diff(target_before.x) > crate::world::SOURCE_OWNED_ATTACK_X
        || attacker.y.abs_diff(target_before.y) > crate::world::SOURCE_OWNED_ATTACK_Y
        || !world.data.passability.is_segment_passable(
            &attack.map_id,
            attacker.x,
            attacker.y,
            target_before.x,
            target_before.y,
            attacker.template.flying,
        )
    {
        return false;
    }

    let mut rng = rand::rngs::SmallRng::from_entropy();
    let resolved = resolve_npc_owned_entity_hit(
        &attacker,
        &target_before,
        &world.data.skills,
        NpcAttackKind::Physical,
        xlqy3_shared::tr!("普通攻击"),
        &mut rng,
    );
    let Some(map) = world.maps.get_mut(&attack.map_id) else {
        return false;
    };
    let Some(target) = map.find_npc_mut(&attack.target_id) else {
        return false;
    };
    target.effects.values[effects::VALUE_SUCK] = resolved.hit.shield_remaining.max(0);
    let damage = if resolved.hit.is_miss {
        0
    } else {
        resolved
            .hit
            .damage
            .max(0)
            .min(target.template.life_max.max(0))
            .min(target.hp.max(0))
    };
    target.hp = target.hp.saturating_sub(damage).max(0);
    if target.hp == 0 {
        target.state = EntityState::Dead;
        target.ai_timer = 0;
        target.owned_target_id.clear();
    } else if target.owned_target_id.is_empty() {
        target.owned_target_id.clone_from(&attacker.id);
    }
    let target_x = target.x;
    let target_y = target.y;
    let target_life = target.hp;
    let target_life_max = target.template.life_max;
    let target_name = target.template.name.clone();
    let changed = crate::world::npc_view(target);
    let direction = crate::movement::source_direction_from_vector(
        i32::from(target_x) - i32::from(attacker.x),
        i32::from(target_y) - i32::from(attacker.y),
    );
    map.broadcast(S2cMsg::ActionResult {
        kind: ActionKind::BasicAttack,
        result: if resolved.hit.is_miss {
            ActionResultKind::Miss
        } else if target_life == 0 {
            ActionResultKind::Killed
        } else {
            ActionResultKind::Hit
        },
        actor_id: attacker.id,
        target_id: attack.target_id.clone(),
        ability: xlqy3_shared::tr!("普通攻击").into(),
        actor_x: attacker.x,
        actor_y: attacker.y,
        target_x,
        target_y,
        direction,
        damage,
        target_life,
        target_life_max,
        critical: resolved.hit.is_crit && !resolved.hit.is_miss,
        item_name: String::new(),
        quantity: 0,
        map_id: attack.map_id.clone(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    });
    map.broadcast(S2cMsg::PlayerHit {
        target: target_name,
        attacker: attacker.template.name.clone(),
        damage,
        element: resolved.hit.element,
        is_crit: resolved.hit.is_crit,
        is_miss: resolved.hit.is_miss,
    });
    map.broadcast(S2cMsg::NpcUpdate {
        id: attack.target_id.clone(),
        hp: target_life,
    });
    map.broadcast(S2cMsg::NpcChanged { npc: changed });
    true
}

pub(crate) fn apply_append_effects(player: &PlayerState, level: &mut crate::skills::SkillLevel) {
    for (name, slot) in [
        ("speed", effects::VALUE_APPEND_SPEED),
        ("fixup", effects::VALUE_APPEND_FIXUP),
        ("faint", effects::VALUE_APPEND_FAINT),
    ] {
        level
            .effects
            .insert(name.to_string(), player.effects.values[slot]);
    }
}

#[cfg(test)]
fn resolve_player_npc_physical_hit(
    player: &PlayerState,
    target: &NpcTemplate,
    rng: &mut impl Rng,
) -> HitResult {
    resolve_player_npc_hit(player, target, PrimaryDamage::Physical, None, rng)
}

fn source_applied_damage(calculated_damage: i32, target_life: i32) -> i32 {
    calculated_damage.min(target_life)
}

/// Source `NpcBeKilled` boss notice 「『NPC』被『玩家』杀死了」, sent only
/// for `m_Class > 1`.
pub(crate) fn boss_kill_notice(source_class: u8, npc_name: &str, owner: &str) -> Option<String> {
    (source_class > 1).then(|| xlqy3_shared::tr!("『{}』被『{}』杀死了", npc_name, owner).into())
}

/// Rebuild the selected `NpcBeKilled` reward immediately before its
/// per-recipient level-gap and party branches.
///
/// Generated templates retain the already-combined ordinary base plus
/// persistent boss bonus. Windows multiplies only the former, then adds the
/// boss portion, so split it with the retained source class/type fields.
fn source_team_activity_exp(
    exp_reward: i64,
    source_class: u8,
    source_type: u8,
    contributor_count: usize,
    limit: i32,
) -> i64 {
    let boss_bonus = if source_class != 0 && source_type == 0 {
        i64::from(source_class) * 100
    } else {
        0
    };
    let ordinary_base = exp_reward.saturating_sub(boss_bonus);
    let multiplier = if limit > 1 {
        i64::try_from(contributor_count)
            .unwrap_or(i64::MAX)
            .min(i64::from(limit))
    } else {
        1
    };
    ordinary_base
        .saturating_mul(multiplier)
        .saturating_add(boss_bonus)
}

#[derive(Debug)]
struct DeferredDropRoll {
    drop_section: String,
    npc_name: String,
    min_drop_count: u8,
    max_drop_count: u8,
    npc_class: u8,
    contributor: String,
    task_vars: HashMap<String, i32>,
}

/// Reconstruct the original `任务记录` lookup used by `NpcDropTaskItem`.
///
/// Canonical task execution stores those records in `task_state.source_logs`.
/// Older durable rows used flattened `task_<id>` compatibility variables, so
/// retain them only when no canonical value exists.
fn source_drop_task_vars(player: &PlayerState) -> HashMap<String, i32> {
    let mut values = player.task_vars.clone();
    for (task_id, progress) in &player.task_state.source_logs {
        values.insert(format!("task_{task_id}"), *progress);
    }
    values.into_inner()
}

/// Map-visible and cross-session consequences of one resolved NPC hit.
///
/// `process_attack` changes the NPC, but the authenticated session commits
/// the player. Keeping publication
/// here prevents a death, drop, party rotation, or remote reward from escaping
/// before that commit succeeds.
#[derive(Debug)]
pub(crate) struct AttackPublication {
    map_id: String,
    target_id: String,
    public_events: Vec<S2cMsg>,
    remote_rewards: Vec<crate::world::CombatReward>,
    deferred_drop_rolls: Vec<DeferredDropRoll>,
    drop_x: u16,
    drop_y: u16,
    rollback_npc: Option<NpcInstance>,
    source_script_before: Option<crate::death_scripts::SourceScriptState>,
    source_world_messages: Vec<String>,
    source_spawns: Vec<crate::death_scripts::SourceSpawnIntent>,
    source_logs: Vec<(String, String, String)>,
    source_runtime_errors: Vec<String>,
}

impl AttackPublication {
    pub(crate) fn push_public_event(&mut self, event: S2cMsg) {
        self.public_events.push(event);
    }

    pub(crate) fn correlate_skill_action(&mut self, skill_id: &str, client_action_id: u64) {
        for event in &mut self.public_events {
            if let S2cMsg::ActionResult {
                skill_id: event_skill_id,
                client_action_id: event_client_action_id,
                ..
            } = event
            {
                *event_skill_id = skill_id.to_string();
                *event_client_action_id = client_action_id;
            }
        }
    }

    pub(crate) async fn publish(self, world: &SharedWorld) {
        crate::session::world_job::on_world(world, |job_world| self.publish_in(&mut *job_world))
            .await
    }

    /// [`publish`] on the world itself (inside a world job).
    pub(crate) fn publish_in(self, world: &mut crate::world::World) {
        for reward in self.remote_rewards {
            let target = reward.target_player.clone();
            world
                .mailboxes
                .combat
                .post(&target, crate::world::CombatSessionEvent::Reward(reward));
        }

        let mut rng = rand::thread_rng();
        let mut dropped_names = Vec::new();
        let mut appeared_items = Vec::new();
        {
            let crate::world::World {
                data: game_data,
                v3,
                source_drops,
                parties,
                maps,
                ..
            } = &mut *world;
            let crate::world::GameData { items, .. } = &**game_data;
            if let Some(map) = maps.get_mut(&self.map_id) {
                for roll in self.deferred_drop_rolls {
                    source_drops.roll_npc_with(
                        &roll.drop_section,
                        &roll.npc_name,
                        roll.min_drop_count,
                        roll.max_drop_count,
                        &roll.task_vars,
                        &mut rng,
                        |drop, rng| {
                            let creation_kind = match drop.kind {
                                crate::loot::SourceDropKind::Item => {
                                    crate::items::SourceNpcDropKind::Specific
                                }
                                crate::loot::SourceDropKind::Common => {
                                    crate::items::SourceNpcDropKind::Common
                                }
                                crate::loot::SourceDropKind::Task => {
                                    crate::items::SourceNpcDropKind::Task
                                }
                            };
                            let name = match drop.kind {
                                crate::loot::SourceDropKind::Task => drop.item_name.as_str(),
                                _ => v3.original_drop(items, &self.map_id, &drop.item_name),
                            };
                            let item = match items.new_npc_drop_slot(
                                name,
                                roll.npc_class,
                                creation_kind,
                                rng,
                            ) {
                                Ok(item) => item,
                                Err(error) => {
                                    tracing::warn!(
                                        item = %drop.item_name,
                                        %error,
                                        "source NPC drop references an invalid item"
                                    );
                                    return;
                                }
                            };
                            let x = (i32::from(self.drop_x) + rng.gen_range(-64..=64))
                                .clamp(0, i32::from(u16::MAX))
                                as u16;
                            let y = (i32::from(self.drop_y) + rng.gen_range(-32..=32))
                                .clamp(0, i32::from(u16::MAX))
                                as u16;
                            let owner = if drop.kind == crate::loot::SourceDropKind::Task {
                                roll.contributor.clone()
                            } else {
                                parties
                                    .find_by_member_mut_for_loot(&roll.contributor)
                                    .map(|party| {
                                        crate::party::XlqyPartyExt::take_loot_owner(
                                            party,
                                            &roll.contributor,
                                        )
                                    })
                                    .unwrap_or_else(|| roll.contributor.clone())
                            };
                            let id = map.drop_item_with_rng(item, x, y, owner, rng);
                            let floor = map
                                .floor_items
                                .iter()
                                .rev()
                                .find(|item| item.id == id)
                                .expect("new source floor item");
                            dropped_names.push(floor.item.name.clone());
                            appeared_items.push(crate::world::floor_item_view(floor));
                        },
                    );
                }
            }
        }

        if let Some(map) = world.maps.get_mut(&self.map_id) {
            for mut event in self.public_events {
                if let S2cMsg::NpcDied { id, drops, .. } = &mut event {
                    if id == &self.target_id {
                        *drops = dropped_names.clone();
                    }
                }
                map.broadcast(event);
            }
            for item in appeared_items {
                map.broadcast(S2cMsg::FloorItem {
                    item,
                    appeared: true,
                });
            }
        }
        for text in self.source_world_messages {
            for map in world.maps.values() {
                map.broadcast(xlqy3_shared::chat_channel::announcement(text.clone()));
            }
        }
        for intent in self.source_spawns {
            world.spawn_source_script_npcs(&intent, &mut rng);
        }
        for (category, subject, detail) in self.source_logs {
            tracing::info!(%category, %subject, %detail, "source death-script log");
        }
        for error in self.source_runtime_errors {
            tracing::warn!(%error, "source death-script runtime error");
        }
    }

    /// Restore a kill reservation when the actor's durable reward cannot be
    /// committed. A dead NPC cannot accept another hit, so this conditional
    /// replacement cannot erase a later contributor's successful attack.
    pub(crate) async fn rollback(&self, world: &SharedWorld) {
        crate::session::world_job::on_world(world, |job_world| self.rollback_in(&mut *job_world))
            .await
    }

    /// [`rollback`] on the world itself (inside a world job).
    pub(crate) fn rollback_in(&self, world: &mut crate::world::World) {
        if let Some(before) = &self.source_script_before {
            world.source_death_scripts.restore_state(before.clone());
        }
        if let Some(before) = &self.rollback_npc {
            if let Some(npc) = world
                .maps
                .get_mut(&self.map_id)
                .and_then(|map| map.find_npc_mut(&self.target_id))
            {
                let reserved_live_hp = self.public_events.iter().find_map(|event| match event {
                    S2cMsg::NpcUpdate { id, hp } if id == &self.target_id => Some(*hp),
                    _ => None,
                });
                if npc.state == EntityState::Dead || reserved_live_hp == Some(npc.hp) {
                    *npc = before.clone();
                }
            }
        }
    }
}

/// Resolve a source physical player hit and enqueue it to the victim's owning
/// authenticated session. The victim session owns damage, death, punishment,
/// persistence, and only then the public map outcome.
pub fn process_pvp_basic_attack_in(
    target_id: &str,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    ability: &str,
) -> Result<bool> {
    let mut rng = rand::rngs::SmallRng::from_entropy();
    let target =
        match world.validate_basic_player_target(&player.map, player.x, player.y, target_id) {
            Ok(target) => target.clone(),
            Err(_) => return Ok(false),
        };
    if !world.player_can_damage_player(player, &target) {
        return Ok(false);
    }
    let Some(sender) = world.mailboxes.combat.address(&target.name) else {
        return Ok(false);
    };

    let attacker = effects::effective_player_stats(player, &world.data.skills);
    let defender = effects::effective_player_stats(&target, &world.data.skills);
    let hit = resolve_damage(
        DamageInput {
            attacker_attack: attacker.attack,
            defender_defence: defender.defence,
            skill: None,
            primary: PrimaryDamage::Physical,
            accuracy: attacker.accuracy,
            dodge: defender.dodge,
            attacker_level: player.level,
            defender_level: target.level,
            defender_life_max: defender.life_max,
            attacker_element: attacker.attack_element,
            defender_element: defender.defend_element,
            modifiers: DamageModifiers {
                attacker_rage: attacker.dander_max > 0 && player.dander >= attacker.dander_max,
                // C++ AddSpcDander only sets EFFECT_ATTACK; EFFECT_DEFEND is never set.
                defender_rage: false,
                critical_bonus: attacker.critical_bonus,
                attack_immunity: target.effects.timers[effects::TIMER_IMMUNITY] > 0,
                wu_immunity: target.effects.timers[effects::TIMER_IMMUNITY_WU] > 0,
                shield: target.effects.values[effects::VALUE_SUCK],
                attack_wu_bonus: player.effects.values[effects::VALUE_ATTACK_WU],
                defend_wu_bonus: target.effects.values[effects::VALUE_DEFEND_WU],
            },
        },
        &mut rng,
    );
    let damage = target.perks.reduce(crate::source_flags::player_damage(player, hit.damage));
    // `SpcBeAttackByMpc` wears the attacker's weapon with the hit after its
    // minimum-one and victim-life-maximum clamps (GameMain.cpp:4986-4993).
    let wear_life = (if hit.is_miss { 0 } else { damage })
        .max(1)
        .min(defender.life_max.max(1));
    apply_source_weapon_wear(player, &world.data.items, wear_life);
    let direction = crate::movement::source_direction_from_vector(
        i32::from(target.x) - i32::from(player.x),
        i32::from(target.y) - i32::from(player.y),
    );
    let event = crate::world::PvpHit {
        target_player: target.name,
        attacker_name: player.name.clone(),
        attacker_entity_id: player_entity_id(&player.name),
        map_id: player.map.clone(),
        action_kind: ActionKind::BasicAttack,
        ability: ability.to_string(),
        attacker_x: player.x,
        attacker_y: player.y,
        direction,
        damage,
        shield_remaining: hit.shield_remaining,
        critical: hit.is_crit,
        is_miss: hit.is_miss,
        element: hit.element,
        source: crate::world::PvpHitSource::Basic,
    };
    Ok(sender
        .send(crate::world::CombatSessionEvent::PlayerHit(event))
        .is_ok())
}

/// Source `DelSpcHurt` damage for a player skill on a player
/// (GameMain.cpp:19244-19268): an ATTACK skill whose `m_ReqPro` is 释家 uses
/// `GetAttackLife(Mpc, Spc, Skill)`, every other ATTACK skill
/// `GetMagicLife(Mpc, Spc, Skill)`; a LOWER skill deals its fixed `m_Life`.
/// The attacker's `FLAG_DAMAGE` doubling (`SpcBeAttackByMpc`) is applied here.
pub(crate) fn resolve_player_skill_player_hit(
    attacker: &PlayerState,
    target: &PlayerState,
    template: &crate::skills::SkillTemplate,
    level: &crate::skills::SkillLevel,
    catalogue: &crate::skills::SkillCatalogue,
    rng: &mut impl Rng,
) -> HitResult {
    let attacker_stats = effects::effective_player_stats(attacker, catalogue);
    let defender = effects::effective_player_stats(target, catalogue);
    let mut hit = if template.func == "6" {
        HitResult {
            damage: level
                .stat_bonus
                .bonus_life
                .max(1)
                .min(defender.life_max.max(1)),
            is_miss: false,
            is_crit: false,
            element: attacker_stats.attack_element,
            element_bonus: false,
            shield_remaining: target.effects.values[effects::VALUE_SUCK].max(0),
        }
    } else {
        let attack = level.attack.clone().unwrap_or_default();
        let primary = if template.req_profession == "释家" {
            PrimaryDamage::Physical
        } else {
            PrimaryDamage::Magical
        };
        resolve_damage(
            DamageInput {
                attacker_attack: attacker_stats.attack,
                defender_defence: defender.defence,
                skill: Some(SkillDamage {
                    attack: DamageChannels {
                        physical: attack.phys,
                        magical: attack.magic,
                        fire: attack.fire,
                        lightning: attack.lightning,
                        ice: attack.ice,
                        poison: attack.poison,
                    },
                    percent: level.percent == 1,
                }),
                primary,
                accuracy: attacker_stats.accuracy,
                dodge: defender.dodge,
                attacker_level: attacker.level,
                defender_level: target.level,
                defender_life_max: defender.life_max,
                attacker_element: attacker_stats.attack_element,
                defender_element: defender.defend_element,
                modifiers: DamageModifiers {
                    attacker_rage: attacker_stats.dander_max > 0
                        && attacker.dander >= attacker_stats.dander_max,
                    // C++ AddSpcDander only sets EFFECT_ATTACK; EFFECT_DEFEND is never set.
                    defender_rage: false,
                    critical_bonus: attacker_stats.critical_bonus,
                    attack_immunity: target.effects.timers[effects::TIMER_IMMUNITY] > 0,
                    wu_immunity: target.effects.timers[effects::TIMER_IMMUNITY_WU] > 0,
                    shield: target.effects.values[effects::VALUE_SUCK],
                    attack_wu_bonus: attacker.effects.values[effects::VALUE_ATTACK_WU],
                    defend_wu_bonus: target.effects.values[effects::VALUE_DEFEND_WU],
                },
            },
            rng,
        )
    };
    hit.damage = target
        .perks
        .reduce(crate::source_flags::player_damage(attacker, hit.damage));
    hit
}

/// `RecvNpcBeAttack` m_Check[9] gate (GameMain.cpp:4347-4356). Returns
/// whether this physical hit is accepted; a rejected early hit increments the
/// counter, which `SpcOnTimer` decrements once per second.
pub(crate) fn source_accept_physical_hit(player: &mut PlayerState) -> bool {
    if player.source_attack_check == 0 {
        player.source_attack_check = 1;
        true
    } else {
        player.source_attack_check = player.source_attack_check.saturating_add(1);
        false
    }
}

/// `NpcBeAttackBySpc` guild-arena gate (`m_PkMode == 3`, GameMain.cpp:4518).
pub(crate) fn source_guild_arena_level_gap_blocks(
    pk_mode: u8,
    player_level: u8,
    npc_level: u8,
) -> bool {
    pk_mode == 3 && player_level.abs_diff(npc_level) > 10
}

/// Minimum attacks per 1 point of weapon durability loss, preventing late-game
/// 5-digit crits from shattering a weapon in 1–2 minutes while keeping steady wear.
const V3_WEAPON_WEAR_HITS_MIN: i32 = 12;
/// Minimum hits taken per 1 point of armour durability loss per rotated piece.
const V3_ARMOUR_WEAR_HITS_MIN: i32 = 8;

/// Recalibrated per-hit durability wear contribution: caps single-hit wear at
/// `hurt_max / min_hits_per_point` so high damage never causes runaway wear.
pub(crate) fn calibrated_combat_wear_life(
    raw_life: i32,
    hurt_max: i32,
    min_hits_per_point: i32,
) -> i32 {
    if raw_life <= 0 {
        return 0;
    }
    let cap = (hurt_max.max(200) / min_hits_per_point.max(1)).max(1);
    raw_life.min(cap)
}

/// Apply `SubWeaponWear` with calibrated per-hit wear cap and, when the weapon
/// broke, rebuild player stats so a zero-durability weapon stops contributing.
pub(crate) fn apply_source_weapon_wear(
    player: &mut PlayerState,
    items: &crate::items::ItemCatalogue,
    life: i32,
) -> crate::equipment::WeaponWearOutcome {
    let hurt_max = player
        .inventory
        .equip
        .iter()
        .flatten()
        .find(|it| it.kind == 6)
        .and_then(|it| items.definition(&it.name))
        .map_or(2_000, |d| d.stats.hurt_max);
    let eff_life = calibrated_combat_wear_life(life, hurt_max, V3_WEAPON_WEAR_HITS_MIN);
    let outcome = crate::equipment::sub_weapon_wear(player, items, eff_life);
    if outcome.broke {
        crate::equipment::recalculate_player(player, items, crate::inventory::source_local_day());
    }
    outcome
}

/// Apply `SubEquipWear` with calibrated per-hit wear cap (combat hits only;
/// natural online wear keeps its gentle `unit_hurt` cadence) and rebuild stats on break.
pub(crate) fn apply_source_armour_wear(
    player: &mut PlayerState,
    items: &crate::items::ItemCatalogue,
    life: i32,
    natural: bool,
) -> crate::equipment::WeaponWearOutcome {
    let eff_life = if natural {
        life
    } else {
        let hurt_max = player
            .inventory
            .equip
            .iter()
            .flatten()
            .find(|it| it.kind < 6 && it.kind != 1 && it.kind != 2)
            .and_then(|it| items.definition(&it.name))
            .map_or(2_000, |d| d.stats.hurt_max);
        calibrated_combat_wear_life(life, hurt_max, V3_ARMOUR_WEAR_HITS_MIN)
    };
    let outcome = crate::equipment::sub_equip_wear(player, items, eff_life, natural);
    if outcome.broke {
        crate::equipment::recalculate_player(player, items, crate::inventory::source_local_day());
    }
    outcome
}

/// 吸血: a share of the damage done to a monster heals the attacker. Returns
/// whether it did.
fn drain_life(player: &mut PlayerState, damage: i32, life_max: i32) -> bool {
    let share = player.perks.lifesteal_pct / 100.0;
    let healed = (f64::from(damage) * share).round() as i32;
    let missing = life_max.saturating_sub(player.life);
    if healed <= 0 || missing <= 0 || player.life <= 0 {
        return false;
    }
    player.life += healed.min(missing);
    true
}

fn weapon_wear_events(
    player: &PlayerState,
    outcome: crate::equipment::WeaponWearOutcome,
) -> Vec<S2cMsg> {
    if !outcome.durability_changed {
        return Vec::new();
    }
    vec![S2cMsg::Inventory {
        inv: player.inventory.clone(),
        gold: player.gold,
        store_gold: player.store_gold,
        item_gold: player.item_gold,
        cloth_appearance: player.cloth_appearance,
        weapon_appearance: player.weapon_appearance,
    }]
}

/// Process an attack from `player` against NPC `target_id`.
///
/// Returns an `AttackResult` if the attack was valid.
pub async fn process_attack(
    target_id: &str,
    player: &mut PlayerState,
    world: &SharedWorld,
    action_kind: ActionKind,
    ability: &str,
) -> Result<Option<AttackResult>> {
    process_player_npc_damage(target_id, player, world, action_kind, ability, None, None).await
}

/// Resolve a player physical/attack-skill hit against another character's
/// transient summon.
///
/// The target owner's PK relations are authoritative, but summon life is map
/// runtime state: death grants no contribution, loot, task credit, EXP,
/// numen, honor, or durable victim mutation.
pub fn process_summon_target_attack_in(
    target_id: &str,
    player: &PlayerState,
    world: &mut crate::world::World,
    action_kind: ActionKind,
    ability: &str,
) -> Result<Option<AttackResult>> {
    if player.life <= 0 || player.dead {
        return Ok(None);
    }
    let mut rng = rand::rngs::SmallRng::from_entropy();
    let (
        hit,
        applied_damage,
        target_name,
        target_life,
        target_life_max,
        target_x,
        target_y,
        target_changed,
        target_before,
        direction,
    ) = {
        let w = &mut *world;
        let target = match action_kind {
            ActionKind::BasicAttack => w.validate_basic_summon_target(player, target_id),
            ActionKind::Skill => w.validate_summon_attack_target(player, target_id),
            _ => return Ok(None),
        };
        let Ok(target) = target else {
            return Ok(None);
        };
        let target_before = target.clone();
        let attacker = effects::effective_player_stats(player, &w.data.skills);
        let (primary, skill_damage) = if action_kind == ActionKind::Skill {
            let Some(entry) = player.skills.iter().find(|skill| skill.name == ability) else {
                return Ok(None);
            };
            let Some(template) = w.data.skills.template_for_entry(entry) else {
                return Ok(None);
            };
            // `RecvSummonBeMagic` only calls SummonBeAttackByMpc for
            // `FUNC_ATTACK`; lower/buff functions do not mutate the summon.
            if template.func != "3" {
                return Ok(None);
            }
            let Some(level) = template
                .levels
                .get(usize::from(entry.level.saturating_sub(1)))
            else {
                return Ok(None);
            };
            let attack = level.attack.clone().unwrap_or_default();
            (
                source_skill_primary(player.profession),
                Some(SkillDamage {
                    attack: DamageChannels {
                        physical: attack.phys,
                        magical: attack.magic,
                        fire: attack.fire,
                        lightning: attack.lightning,
                        ice: attack.ice,
                        poison: attack.poison,
                    },
                    percent: level.percent == 1,
                }),
            )
        } else {
            (PrimaryDamage::Physical, None)
        };
        let hit = resolve_effective_player_npc_hit(
            player,
            attacker,
            &target_before,
            primary,
            skill_damage,
            &mut rng,
        );
        let map = w
            .maps
            .get_mut(&player.map)
            .expect("validated summon target map");
        let target = map
            .find_npc_mut(target_id)
            .expect("validated summon target");
        target.effects.values[effects::VALUE_SUCK] = hit.shield_remaining.max(0);
        let applied_damage = if hit.is_miss {
            0
        } else {
            hit.damage
                .max(0)
                .min(target.template.life_max.max(0))
                .min(target.hp.max(0))
        };
        target.hp = target.hp.saturating_sub(applied_damage).max(0);
        if target.hp == 0 {
            target.state = EntityState::Dead;
            target.ai_timer = 0;
            target.owned_target_id.clear();
        } else if target.owned_target_id.is_empty() {
            // `KmNpc::BeAttacked` assigns the attacker to both owned slots
            // before the victim's next client-AI retaliation pass.
            target.owned_target_id = player_entity_id(&player.name);
        }
        let direction = crate::movement::source_direction_from_vector(
            i32::from(target.x) - i32::from(player.x),
            i32::from(target.y) - i32::from(player.y),
        );
        (
            hit,
            applied_damage,
            target.template.name.clone(),
            target.hp,
            target.template.life_max,
            target.x,
            target.y,
            crate::world::npc_view(target),
            target_before,
            direction,
        )
    };

    let action_result = S2cMsg::ActionResult {
        kind: action_kind,
        result: if hit.is_miss {
            ActionResultKind::Miss
        } else if target_life == 0 {
            ActionResultKind::Killed
        } else {
            ActionResultKind::Hit
        },
        actor_id: player_entity_id(&player.name),
        target_id: target_id.to_string(),
        ability: ability.to_string(),
        actor_x: player.x,
        actor_y: player.y,
        target_x,
        target_y,
        direction,
        damage: applied_damage,
        target_life,
        target_life_max,
        critical: hit.is_crit && !hit.is_miss,
        item_name: String::new(),
        quantity: 0,
        map_id: player.map.clone(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    };
    let public_events = vec![
        action_result.clone(),
        S2cMsg::PlayerHit {
            target: target_name.clone(),
            attacker: player.name.clone(),
            damage: applied_damage,
            element: hit.element,
            is_crit: hit.is_crit,
            is_miss: hit.is_miss,
        },
        S2cMsg::NpcUpdate {
            id: target_id.to_string(),
            hp: target_life,
        },
        S2cMsg::NpcChanged {
            npc: target_changed,
        },
    ];
    Ok(Some(AttackResult {
        npc_name: target_name,
        killed: target_life == 0,
        leveled_up: false,
        new_level: player.level,
        by_pet: false,
        action_result,
        direct_events: Vec::new(),
        publication: Some(AttackPublication {
            map_id: player.map.clone(),
            target_id: target_id.to_string(),
            public_events,
            remote_rewards: Vec::new(),
            deferred_drop_rolls: Vec::new(),
            drop_x: target_x,
            drop_y: target_y,
            rollback_npc: Some(target_before),
            source_script_before: None,
            source_world_messages: Vec::new(),
            source_spawns: Vec::new(),
            source_logs: Vec::new(),
            source_runtime_errors: Vec::new(),
        }),
    }))
}

/// Settle one owner-session pet/summon hit through the same contribution,
/// death-script, reward, drop, and task-credit pipeline as a direct player
/// attack.
pub(crate) async fn process_owned_summon_attack(
    attack: &crate::world::OwnedSummonAttack,
    player: &mut PlayerState,
    world: &SharedWorld,
) -> Result<Option<AttackResult>> {
    process_player_npc_damage(
        &attack.target_id,
        player,
        world,
        ActionKind::BasicAttack,
        xlqy3_shared::tr!("普通攻击"),
        None,
        Some((&attack.summon_id, &attack.map_id)),
    )
    .await
}

/// Apply source rebound damage through the same `NpcBeAttackBySpc` settlement
/// used by an ordinary player hit. The amount has already been calculated from
/// the NPC's incoming hit and the defender's rebound percentage, so it must not
/// pass through the player's attack formula a second time.
pub(crate) async fn process_reflected_npc_damage(
    target_id: &str,
    player: &mut PlayerState,
    world: &SharedWorld,
    damage: i32,
) -> Result<Option<AttackResult>> {
    if damage <= 0 {
        return Ok(None);
    }
    process_player_npc_damage(
        target_id,
        player,
        world,
        ActionKind::Skill,
        xlqy3_shared::tr!("伤害反弹"),
        Some(FixedHit::Rebound(damage)),
        None,
    )
    .await
}

/// A hit whose damage is known before it lands.
#[derive(Debug, Clone, Copy)]
enum FixedHit {
    /// A monster's hit thrown back at it.
    Rebound(i32),
    /// A pet's 冰刃溅射 on a monster beside the one that was hit.
    Splash(i32),
}

/// Above every critical roll.
const SURE_CRITICAL: i32 = 1_000;

/// A world boss, classic map boss (`source_class >= 2`), or the boss of a 通天塔 floor.
fn is_ranked_boss(npc: &NpcInstance) -> bool {
    npc.template.source_class >= 2
        || npc.id.starts_with("v3_boss_")
        || (npc.spawn_id.starts_with("dungeon/")
            && npc.spawn_id.contains("/floor-")
            && npc.spawn_id.ends_with("/boss"))
}

/// 冰刃溅射 of a pet: `hit`, the result of a player's hit on a monster, may
/// also strike the nearest monsters around it.
pub(crate) async fn splash(
    hit: &S2cMsg,
    player: &mut PlayerState,
    world: &SharedWorld,
) -> Result<Vec<AttackResult>> {
    let perks = player.perks;
    let S2cMsg::ActionResult {
        target_id,
        target_x,
        target_y,
        damage,
        ..
    } = hit
    else {
        return Ok(Vec::new());
    };
    let share = (f64::from(*damage) * perks.cleave_pct / 100.0).round() as i32;
    let rolled = perks.cleave_chance > 0.0
        && rand::rngs::SmallRng::from_entropy().gen_bool(perks.cleave_chance);
    if share <= 0 || !rolled {
        return Ok(Vec::new());
    }
    let area = crate::v3_config::current().pets_gacha.cleave_area;
    let map_id = player.map.clone();
    let near = crate::session::world_job::on_world(world, |world| {
        let map = world.maps.get(&map_id);
        let npcs = map.into_iter().flat_map(|map| &map.npcs);
        let mut near: Vec<(u32, String)> = npcs
            .filter(|npc| npc.entity_kind == EntityKind::Enemy && npc.is_alive())
            .filter(|npc| npc.id != *target_id)
            .filter_map(|npc| {
                let across = u32::from(npc.x.abs_diff(*target_x));
                let distance = across.max(u32::from(npc.y.abs_diff(*target_y)) * 2);
                (distance <= u32::from(area.radius_px)).then(|| (distance, npc.id.clone()))
            })
            .collect();
        near.sort();
        near.truncate(area.max_targets);
        near
    })
    .await;
    let is_flame_cleave = crate::pets::pet_out(player)
        .and_then(|name| crate::v3_config::current().pets_gacha.mythic_passives.get(name))
        .is_some_and(|passive| passive.wuxing_atk_pct > 0);
    let ability = if is_flame_cleave {
        xlqy3_shared::tr!("烈焰溅射")
    } else {
        xlqy3_shared::tr!("冰刃溅射")
    };
    let mut results = Vec::new();
    for (_, id) in near {
        let splash = process_player_npc_damage(
            &id,
            player,
            world,
            ActionKind::Skill,
            ability,
            Some(FixedHit::Splash(share)),
            None,
        );
        results.extend(splash.await?);
    }
    Ok(results)
}

async fn process_player_npc_damage(
    target_id: &str,
    player: &mut PlayerState,
    world: &SharedWorld,
    action_kind: ActionKind,
    ability: &str,
    fixed: Option<FixedHit>,
    owned_summon: Option<(&str, &str)>,
) -> Result<Option<AttackResult>> {
    if player.life <= 0 || crate::source_flags::active(player, crate::source_flags::HIDE) {
        return Ok(None);
    }
    let actor_pet_before = player.inventory.equip[9].clone();

    // SmallRng is Send (unlike thread_rng which is Rc-backed).
    let mut rng = rand::rngs::SmallRng::from_entropy();

    // Lock world, find NPC, apply damage.
    let (
        damage,
        is_miss,
        is_crit,
        npc_name,
        hp_left,
        hp_max,
        target_x,
        target_y,
        actor_id,
        actor_x,
        actor_y,
        actor_direction,
        attack_element,
        changed,
        npc_before,
        death_script,
        weapon_wear,
        kill_snapshot,
        healed,
        is_pet_hit,
    ) = {
        // A world job (stage 3a, `session::world_job`).
        let job_result = crate::session::world_job::run(world, player, |job_world, job_player| {
            crate::session::world_job::with_player(
                job_world,
                job_player,
                |job_world, player| -> std::ops::ControlFlow<_, _> {
                    let w = &mut *job_world;
                    let mut attacker = effects::effective_player_stats(player, &w.data.skills);
                    let summon = if let Some((summon_id, map_id)) = owned_summon {
                        if map_id != player.map {
                            return std::ops::ControlFlow::Break(Ok(None));
                        }
                        w.maps
                            .get(map_id)
                            .and_then(|map| map.find_npc(summon_id))
                            .filter(|summon| {
                                matches_queued_owned_attack(summon, &player.name, target_id)
                            })
                            .cloned()
                    } else {
                        None
                    };
                    if owned_summon.is_some() && summon.is_none() {
                        return std::ops::ControlFlow::Break(Ok(None));
                    }
                    let (primary, skill_damage, skill_effect) = if fixed.is_some() {
                        (PrimaryDamage::Physical, None, None)
                    } else if summon.is_some() {
                        (PrimaryDamage::Physical, None, None)
                    } else if action_kind == ActionKind::Skill {
                        let Some(entry) = player.skills.iter().find(|skill| skill.name == ability)
                        else {
                            return std::ops::ControlFlow::Break(Ok(None));
                        };
                        let Some(template) = w.data.skills.template_for_entry(entry) else {
                            return std::ops::ControlFlow::Break(Ok(None));
                        };
                        if !matches!(template.func.as_str(), "3" | "6") {
                            return std::ops::ControlFlow::Break(Ok(None));
                        }
                        let Some(level) = template
                            .levels
                            .get(usize::from(entry.level.saturating_sub(1)))
                        else {
                            return std::ops::ControlFlow::Break(Ok(None));
                        };
                        let template = template.clone();
                        let level = level.clone();
                        let attack = level.attack.clone().unwrap_or_default();
                        (
                            source_skill_primary(player.profession),
                            (template.func == "3").then_some(SkillDamage {
                                attack: DamageChannels {
                                    physical: attack.phys,
                                    magical: attack.magic,
                                    fire: attack.fire,
                                    lightning: attack.lightning,
                                    ice: attack.ice,
                                    poison: attack.poison,
                                },
                                percent: level.percent == 1,
                            }),
                            Some((template, level)),
                        )
                    } else {
                        (PrimaryDamage::Physical, None, None)
                    };
                    let target = if let Some(summon) = &summon {
                        w.maps
                            .get(&player.map)
                            .and_then(|map| map.find_npc(target_id))
                            .filter(|npc| {
                                npc.entity_kind == EntityKind::Enemy
                                    && npc.is_alive()
                                    && summon.x.abs_diff(npc.x)
                                        <= crate::world::SOURCE_ENTITY_ACTION_RANGE_X
                                    && summon.y.abs_diff(npc.y)
                                        <= crate::world::SOURCE_ENTITY_ACTION_RANGE_Y
                            })
                            .ok_or(crate::world::EntityTargetError::UnknownOrCrossMapEntity)
                    } else if fixed.is_some() {
                        w.maps
                            .get(&player.map)
                            .and_then(|map| map.find_npc(target_id))
                            .filter(|npc| npc.is_alive())
                            .ok_or(crate::world::EntityTargetError::UnknownOrCrossMapEntity)
                    } else if action_kind == ActionKind::BasicAttack {
                        w.validate_basic_attack_target(&player.map, player.x, player.y, target_id)
                    } else {
                        w.validate_skill_enemy_target(&player.map, player.x, player.y, target_id)
                    };
                    if target.is_err() {
                        return std::ops::ControlFlow::Break(Ok(None));
                    }
                    let player_owned_hit = summon.is_none();
                    if player_owned_hit
                        && fixed.is_none()
                        && action_kind == ActionKind::BasicAttack
                    {
                        // `RecvNpcBeAttack` m_Check[9] (GameMain.cpp:4347): one physical
                        // hit per source second; an early hit is dropped and extends the
                        // wait by another second.
                        if !source_accept_physical_hit(player) {
                            return std::ops::ControlFlow::Break(Ok(None));
                        }
                    }
                    let map = match w.maps.get_mut(&player.map) {
                        Some(m) => m,
                        None => return std::ops::ControlFlow::Break(Ok(None)),
                    };
                    let map_pk_mode = map.pk_mode;
                    let npc = match map.find_npc_mut(target_id) {
                        Some(n) if n.is_alive() => n,
                        _ => return std::ops::ControlFlow::Break(Ok(None)),
                    };
                    // `NpcBeAttackBySpc` (GameMain.cpp:4518): guild-arena maps refuse a
                    // player's hit on a monster more than ten levels away. Pet and summon
                    // settlements have no such gate.
                    if player_owned_hit
                        && source_guild_arena_level_gap_blocks(
                            map_pk_mode,
                            player.level,
                            npc.template.level,
                        )
                    {
                        // NpcBeAttackBySpc returns before any damage, but the skill
                        // caller still runs SetNpcStateEffect (GameMain.cpp:4460-4470).
                        if let Some((template, mut level)) = skill_effect {
                            if template.appendable == 1 {
                                apply_append_effects(player, &mut level);
                            }
                            effects::apply_npc_skill(npc, &template, &level);
                        }
                        return std::ops::ControlFlow::Break(Ok(None));
                    }
                    let npc_before = npc.clone();
                    let mut healed = false;

                    let hit = if let Some(summon) = &summon {
                        let is_pet = summon.entity_kind == EntityKind::Pet;
                        let sure_crit =
                            is_pet && player.perk_state.next_pet_is_sure_crit(&player.perks);
                        let mut hit = resolve_owned_summon_npc_hit(
                            player,
                            summon,
                            npc,
                            if sure_crit { SURE_CRITICAL } else { 0 },
                            &mut rng,
                        );
                        if is_pet && !hit.is_miss {
                            if !sure_crit || hit.is_crit {
                                player.perk_state.pet_hit_landed(sure_crit);
                            }
                            if is_ranked_boss(npc) {
                                hit.damage = player.perks.against_boss(hit.damage);
                            }
                        }
                        hit
                    } else if let Some(FixedHit::Rebound(damage) | FixedHit::Splash(damage)) = fixed {
                        HitResult {
                            damage: damage.max(0),
                            is_miss: false,
                            is_crit: false,
                            element: attacker.attack_element,
                            element_bonus: false,
                            shield_remaining: npc.effects.values[effects::VALUE_SUCK],
                        }
                    } else if skill_effect
                        .as_ref()
                        .is_some_and(|(template, _)| template.func == "6")
                    {
                        let base = skill_effect
                            .as_ref()
                            .map_or(0, |(_, level)| level.stat_bonus.bonus_life.max(0));
                        let damage = if is_ranked_boss(npc) {
                            player.perks.against_boss(base)
                        } else {
                            base
                        };
                        HitResult {
                            damage,
                            is_miss: false,
                            is_crit: false,
                            element: attacker.attack_element,
                            element_bonus: false,
                            shield_remaining: npc.effects.values[effects::VALUE_SUCK],
                        }
                    } else {
                        let sure_crit = player.perk_state.next_is_sure_crit(&player.perks);
                        if sure_crit {
                            attacker.critical_bonus = SURE_CRITICAL;
                        }
                        let mut hit = resolve_effective_player_npc_hit(
                            player,
                            attacker,
                            npc,
                            primary,
                            skill_damage,
                            &mut rng,
                        );
                        if !hit.is_miss {
                            if !sure_crit || hit.is_crit {
                                player.perk_state.hit_landed(sure_crit);
                            }
                            if is_ranked_boss(npc) {
                                hit.damage = player.perks.against_boss(hit.damage);
                            }
                        }
                        hit
                    };
                    npc.effects.values[effects::VALUE_SUCK] = hit.shield_remaining;
                    let calculated = if hit.is_miss {
                        0
                    } else if summon.is_some() || matches!(fixed, Some(FixedHit::Splash(_))) {
                        // A splash is a share of a hit that was doubled already.
                        hit.damage
                    } else {
                        crate::source_flags::player_damage(player, hit.damage)
                    };
                    let damage = if hit.is_miss {
                        0
                    } else {
                        source_applied_damage(calculated, npc.hp)
                    };
                    // `SubWeaponWear(Spc, Life)` runs on the doubled, not yet life-capped
                    // value inside `NpcBeAttackBySpc`; pet/summon hits do not wear it.
                    let weapon_wear_life = player_owned_hit.then_some(calculated);

                    let is_pet_hit = summon
                        .as_ref()
                        .is_some_and(|s| s.entity_kind == EntityKind::Pet);
                    if !hit.is_miss {
                        npc.hp -= damage;
                    }
                    if (player_owned_hit || is_pet_hit) && fixed.is_none() {
                        healed = drain_life(player, damage, attacker.life_max);
                    }
                    // `AddToSpcList` runs for every accepted hit, including zero damage.
                    npc.record_contribution(&player.name, damage);
                    if npc.hp > 0 {
                        // `NpcBeAttackBySpc` retaliates even when the resolved damage is
                        // zero. A different attacker only takes ownership after becoming
                        // the strictly highest accumulated-damage contributor.
                        npc.select_player_target_after_attack(&player.name);
                        // A companion that strikes draws the monster from its
                        // owner onto itself and keeps it (the owner, 2026-12-25).
                        // The original did so only for a monster nobody had
                        // struck yet (`NpcBeAttackByPet`, GameMain.cpp:12829).
                        if let Some(owned) = summon.as_ref().filter(|_| {
                            npc.target_player == player.name
                                && npc.target_kind == NpcTargetKind::Player
                        }) {
                            npc.target_kind = match owned.entity_kind {
                                EntityKind::Pet => NpcTargetKind::Pet,
                                EntityKind::Summon => NpcTargetKind::Summon,
                                _ => unreachable!("validated owned combat entity kind"),
                            };
                        }
                        // `NpcBeAttackBySpc` cancels an existing 眩晕 (GameMain.cpp:4560-4564)
                        // before the caller's `SetNpcStateEffect` applies this skill's
                        // effects (GameMain.cpp:4460-4462, 2447-2449), so a stun skill
                        // re-stuns the surviving monster.
                        npc.effects.timers[effects::TIMER_FAINT] = 0;
                    }
                    if let Some((template, mut level)) = skill_effect {
                        if template.appendable == 1 {
                            apply_append_effects(player, &mut level);
                        }
                        effects::apply_npc_skill(npc, &template, &level);
                    }
                    // `NpcBeKilled` runs inside the lethal `NpcBeAttackBySpc` and sets
                    // `m_Life = 0`, `NPC_DIE` and `m_Timer = m_ReliveTime` in one step
                    // (GameMain.cpp:14175-14190). The hit and
                    // its settlement are one turn, so the 10-second lifecycle pass
                    // never runs between them.
                    let kill_snapshot = (!hit.is_miss && npc.hp <= 0).then(|| mark_npc_killed(npc));
                    let hp_left = npc.hp;
                    let hp_max = npc.template.life_max;
                    let target_x = npc.x;
                    let target_y = npc.y;
                    let npc_name = npc.template.name.clone();
                    let death_script = npc.template.death_script.clone();
                    let changed =
                        (!hit.is_miss && hp_left > 0).then(|| crate::world::npc_view(npc));
                    if npc.target_player == player.name && npc.target_kind == NpcTargetKind::Player
                    {
                        map.companions_notice(&player.name, target_id);
                    }
                    let (actor_id, actor_x, actor_y, actor_direction, attack_element) =
                        if let Some(summon) = &summon {
                            (
                                summon.id.clone(),
                                summon.x,
                                summon.y,
                                summon.direction,
                                summon.element,
                            )
                        } else {
                            (
                                player_entity_id(&player.name),
                                player.x,
                                player.y,
                                crate::movement::source_direction_from_vector(
                                    i32::from(target_x) - i32::from(player.x),
                                    i32::from(target_y) - i32::from(player.y),
                                ),
                                player.wu_xing_atk,
                            )
                        };
                    let weapon_wear = weapon_wear_life.map_or_else(Default::default, |life| {
                        apply_source_weapon_wear(player, &w.data.items, life)
                    });
                    std::ops::ControlFlow::Continue({
                        (
                            damage,
                            hit.is_miss,
                            hit.is_crit,
                            npc_name,
                            hp_left,
                            hp_max,
                            target_x,
                            target_y,
                            actor_id,
                            actor_x,
                            actor_y,
                            actor_direction,
                            attack_element,
                            changed,
                            npc_before,
                            death_script,
                            weapon_wear,
                            kill_snapshot,
                            healed,
                            is_pet_hit,
                        )
                    })
                },
            )
        })
        .await;
        match job_result {
            std::ops::ControlFlow::Continue(value) => value,
            std::ops::ControlFlow::Break(early) => return early,
        }
    };

    if owned_summon.is_none() {
        crate::session::world_job::run(world, player, |job_world, job_player| {
            crate::session::world_job::with_player(job_world, job_player, |_, player| {
                player.move_direction = actor_direction;
            })
        })
        .await;
    }
    // `NM_SPC_EQUIP_ITEM` for the worn weapon.
    let mut wear_events = weapon_wear_events(player, weapon_wear);
    if healed {
        wear_events.push(crate::session::state_update(player, world).await);
    }
    let action_result = S2cMsg::ActionResult {
        kind: action_kind,
        result: if is_miss {
            ActionResultKind::Miss
        } else if hp_left == 0 {
            ActionResultKind::Killed
        } else {
            ActionResultKind::Hit
        },
        actor_id,
        target_id: target_id.to_string(),
        ability: ability.to_string(),
        actor_x,
        actor_y,
        target_x,
        target_y,
        direction: actor_direction,
        damage: if is_miss { 0 } else { damage },
        target_life: hp_left,
        target_life_max: hp_max,
        critical: is_crit && !is_miss,
        item_name: String::new(),
        quantity: 0,
        map_id: player.map.clone(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    };

    let mut public_events = vec![
        action_result.clone(),
        S2cMsg::PlayerHit {
            target: npc_name.clone(),
            attacker: player.name.clone(),
            damage: if is_miss { 0 } else { damage },
            element: attack_element,
            is_crit,
            is_miss,
        },
    ];
    if let Some(changed) = changed {
        public_events.push(S2cMsg::NpcUpdate {
            id: target_id.to_string(),
            hp: hp_left,
        });
        public_events.push(S2cMsg::NpcChanged { npc: changed });
    }

    let Some(kill_snapshot) = kill_snapshot else {
        return Ok(Some(AttackResult {
            npc_name,
            killed: false,
            leveled_up: false,
            new_level: player.level,
            by_pet: is_pet_hit,
            action_result,
            direct_events: wear_events,
            publication: Some(AttackPublication {
                map_id: player.map.clone(),
                target_id: target_id.to_string(),
                public_events,
                remote_rewards: Vec::new(),
                deferred_drop_rolls: Vec::new(),
                drop_x: target_x,
                drop_y: target_y,
                // A reflected hit is part of the victim session's durable NPC
                // hit transaction. Retain its pre-hit state so a rejected
                // player save cannot leak even a non-lethal NPC mutation.
                rollback_npc: fixed.map(|_| npc_before),
                source_script_before: None,
                source_world_messages: Vec::new(),
                source_spawns: Vec::new(),
                source_logs: Vec::new(),
                source_runtime_errors: Vec::new(),
            }),
        }));
    };
    let has_death_script = !death_script.trim().is_empty();
    let actor_level_before = player.level;

    // NPC killed. `NpcBeKilled` rewards every live, same-map contributor,
    // while loot/death-script ownership belongs to every contributor tied for
    // the highest accumulated applied damage. Keep those two decisions
    // separate; the last hit has no special authority.
    let (
        mut rewards,
        deferred_drop_rolls,
        changed,
        actor_after,
        source_script_before,
        mut source_outcome,
        v3_actor_notices,
    ) = {
        let mut w = world.lease().await;
        let source_team_exp_limit = w.source_team_exp_limit;
        let KillSnapshot {
            exp_reward,
            npc_level,
            drop_table,
            min_drop_count,
            max_drop_count,
            npc_class,
            npc_type,
            contributions,
            changed,
        } = kill_snapshot;
        let activity_exp = source_team_activity_exp(
            exp_reward,
            npc_class,
            npc_type,
            contributions.len(),
            source_team_exp_limit,
        );
        let mut same_map_players: HashMap<String, PlayerState> = w
            .online
            .iter()
            .filter(|(_, state)| state.map == player.map)
            .map(|(name, state)| (name.clone(), state.clone()))
            .collect();
        same_map_players.insert(player.name.clone(), player.clone());
        let eligible_players: HashMap<String, PlayerState> = same_map_players
            .iter()
            .filter(|(_, state)| !state.dead)
            .map(|(name, state)| (name.clone(), state.clone()))
            .collect();
        let eligible_state = |name: &str| eligible_players.get(name).cloned();

        let policy = crate::v3_config::current().policy_for_map(&player.map);
        let no_numen_from = policy.no_numen_from_level;
        let second_numen = w.couples.second_numen_per_kill;

        let mut rewards: HashMap<String, crate::world::CombatReward> = HashMap::new();
        let highest_damage = contributions
            .iter()
            .map(|contribution| contribution.damage)
            .max()
            .unwrap_or(0);
        for contribution in &contributions {
            let Some(contributor) = eligible_state(&contribution.player_name) else {
                continue;
            };
            let level_gap = i32::from(contributor.level) - i32::from(npc_level);
            let base_exp = if level_gap >= 20 { 1 } else { activity_exp };
            let party_snapshot = w.parties.find_by_member(&contributor.name).cloned();
            let active_party = party_snapshot
                .as_ref()
                .filter(|party| party.members().len() > 1);
            let relationship_exp = active_party.map_or(base_exp, |party| {
                party::source_exp_pool(base_exp, party.members().len(), party.policy.exp_mode)
            });

            // `exp` is `Some` for each source `AddSpcFightExp` call. Every
            // call raises its award to at least 1 before flags
            // (GameMain.cpp:14363-14364) and derives its own pet share
            // (14351-14359); `None` awards numen/favor/credit only.
            let mut add_reward =
                |target: &str, exp: Option<i64>, numen: i32, favor: i32, kill_credit: bool| {
                    let reward = rewards.entry(target.to_string()).or_insert_with(|| {
                        crate::world::CombatReward {
                            target_player: target.to_string(),
                            map_id: player.map.clone(),
                            npc_name: npc_name.clone(),
                            npc_class,
                            pet_exp_calls: Vec::new(),
                            exp: 0,
                            numen: 0,
                            favor: 0,
                            honor: 0,
                            kill_credit: false,
                            fetch_on_kill: false,
                            script_operations: Vec::new(),
                            script_messages: Vec::new(),
                            message: String::new(),
                        }
                    });
                    if let Some(exp) = exp {
                        let exp = exp.max(1);
                        reward.pet_exp_calls.push(exp);
                        reward.exp = reward.exp.saturating_add(exp);
                    }
                    reward.numen = reward.numen.saturating_add(numen.max(0));
                    reward.favor = reward.favor.saturating_add(favor.max(0));
                    reward.kill_credit |= kill_credit;
                };

            match active_party {
                Some(party) => {
                    let shares = party::source_exp_shares(
                        base_exp,
                        party.members().len(),
                        party.policy.exp_mode,
                    );
                    match party.policy.exp_mode {
                        party::PartyExpMode::Exclusive => {
                            add_reward(&contributor.name, Some(shares.contributor), 0, 0, false);
                            for member in party
                                .members()
                                .iter()
                                .filter(|member| member.id != contributor.name)
                            {
                                if eligible_state(&member.id).is_some() {
                                    add_reward(&member.id, Some(shares.each_teammate), 0, 0, false);
                                }
                            }
                        }
                        party::PartyExpMode::Shared => {
                            for member in party.members() {
                                if eligible_state(&member.id).is_some() {
                                    add_reward(&member.id, Some(shares.each_teammate), 0, 0, false);
                                }
                            }
                        }
                    }
                }
                None => add_reward(&contributor.name, Some(base_exp), 0, 0, false),
            }
            let earns_numen = level_gap < 20 && !no_numen_from.is_some_and(|level| contributor.level >= level);
            add_reward(&contributor.name, None, i32::from(earns_numen), 0, true);

            if contribution.damage == highest_damage {
                // The selected `NpcBeKilled` maximum-damage block reuses its
                // party-boosted local `Exp` for partner/apprentice bonuses.
                // Partner membership is roster-based; actual delivery still
                // resolves the target in this map. A dead partner receives
                // favor because `AddSpcFavor` has no death gate, while fight
                // EXP/numen retain their own death rejection.
                if let Some(party) = active_party {
                    if !contributor.partner.is_empty()
                        && crate::party::XlqyPartyExt::contains(party, &contributor.partner)
                    {
                        if let Some(partner) = same_map_players.get(&contributor.partner) {
                            let partner_alive = !partner.dead;
                            add_reward(
                                &partner.name,
                                partner_alive.then(|| {
                                    relationship_exp / if contributor.married { 2 } else { 4 }
                                }),
                                i32::from(
                                    second_numen
                                        && partner_alive
                                        && level_gap < 20
                                        && !no_numen_from
                                            .is_some_and(|level| partner.level >= level),
                                ),
                                if contributor.flower == partner.flower {
                                    2
                                } else {
                                    1
                                },
                                false,
                            );
                        }
                    }
                }
                if !contributor.prentice.is_empty() {
                    if let Some(prentice) = eligible_players.get(&contributor.prentice) {
                        add_reward(&prentice.name, Some(relationship_exp / 4), 0, 0, false);
                    }
                }
            }
        }
        for contribution in contributions
            .iter()
            .filter(|contribution| contribution.damage == highest_damage)
        {
            if let Some(reward) = rewards.get_mut(&contribution.player_name) {
                reward.fetch_on_kill = true;
            }
        }
        // Fight reward flags belong to each recipient, including party-share
        // recipients. Apply them after ordinary sharing and before producing
        // remote-session operations so they are never multiplied twice.
        // Event calendar multipliers (operations, design §3.8) follow the
        // per-character flags.
        let calendar_date =
            crate::inventory::source_local_datetime_at(w.simulation_clock.unix_time_ms())
                .date_naive();
        for reward in rewards.values_mut() {
            if let Some(target) = eligible_players.get(&reward.target_player) {
                reward.exp = crate::source_flags::combat_exp(target, reward.exp);
                reward.numen = crate::source_flags::combat_numen(target, reward.numen);
                reward.exp = w.data.event_calendar.scale(
                    crate::operations::calendar::MultiplierKind::KillExp,
                    calendar_date,
                    reward.exp,
                );
                reward.numen = w
                    .data
                    .event_calendar
                    .scale(
                        crate::operations::calendar::MultiplierKind::KillNumen,
                        calendar_date,
                        i64::from(reward.numen),
                    )
                    .clamp(0, i64::from(i32::MAX)) as i32;
            }
            if let Some(target) = same_map_players.get(&reward.target_player) {
                reward.favor = crate::source_flags::favor(target, reward.favor);
            }
        }
        let mut deferred_drop_rolls = Vec::new();
        let mut script_owners = Vec::new();
        for contribution in contributions
            .iter()
            .filter(|contribution| contribution.damage == highest_damage)
        {
            let Some(contributor) = eligible_state(&contribution.player_name) else {
                continue;
            };
            deferred_drop_rolls.push(DeferredDropRoll {
                drop_section: drop_table.clone(),
                npc_name: npc_name.clone(),
                min_drop_count,
                max_drop_count,
                npc_class,
                contributor: contribution.player_name.clone(),
                task_vars: source_drop_task_vars(&contributor),
            });
            script_owners.push(contribution.player_name.clone());
        }
        // Source NpcBeKilled (GameMain.cpp:14332-14336): each top-damage
        // owner of a boss-class NPC (`m_Class > 1`) is announced with
        // `SendMsgToNear` around the NPC.
        for owner in &script_owners {
            if let Some(text) = boss_kill_notice(npc_class, &npc_name, owner) {
                w.send_system_near(&player.map, target_x, target_y, &text);
            }
        }

        // Execute against a private view of every connected player. Base
        // rewards are applied first because that is the Windows call order;
        // only the owning authenticated sessions receive the resulting remote
        // operations after the actor commits.
        let mut v3_actor_notices = Vec::new();
        let v3_now_ms = w.simulation_clock.unix_time_ms();
        let mut script_players = w.online.clone();
        script_players.insert(player.name.clone(), player.clone());
        let killed = causes::kill(&w, &player.name, &npc_name, &player.map);
        if let Some(boss_id) = target_id.strip_prefix("v3_boss_") {
            let before = item_ledger::now_because(killed.clone().as_kind(Kind::WorldBoss));
            let boss_contribs: Vec<(String, u64)> = contributions
                .iter()
                .map(|c| (c.player_name.clone(), c.damage.max(1) as u64))
                .collect();
            if let Some((owner, notice)) = w.v3.settle_live_world_boss_kill(
                boss_id,
                &npc_name,
                &boss_contribs,
                &|name| script_players.get(name).map(crate::v3_service::Wearer::from),
                v3_now_ms,
                &mut rng,
            ) {
                w.send_system_near(&player.map, target_x, target_y, &notice);
                if owner == player.name {
                    v3_actor_notices.push(xlqy3_shared::chat_channel::system_text(notice));
                }
            }
            if let Some(actor) = script_players.get_mut(&player.name) {
                w.because_no_more(actor, before);
            }
        }
        for reward in rewards.values() {
            let Some(target) = script_players.get_mut(&reward.target_player) else {
                continue;
            };
            crate::pets::apply_combat_exp_calls(target, &w.data.items, &reward.pet_exp_calls)?;
            if reward.exp > 0 {
                add_exp(target, reward.exp);
            }
            target.numen = target.numen.saturating_add(reward.numen.max(0));
            target.favor = target.favor.saturating_add(reward.favor.max(0));
            if reward.kill_credit {
                let _ = crate::task_objectives::record_kill(&reward.npc_name, target);
                if reward.target_player == player.name {
                    if let Some(notice) = w.v3.on_live_monster_kill_notice(
                        target,
                        &reward.map_id,
                        &reward.npc_name,
                        reward.npc_class,
                        v3_now_ms,
                        &mut rng,
                    ) {
                        v3_actor_notices.push(notice);
                    }
                }
                // 活跃度: timed-event and world-boss kills.
                crate::rewards::credit_kill(
                    target,
                    w.data.goals.as_deref(),
                    &reward.npc_name,
                    crate::rewards::session::today(&w),
                    !crate::rewards::session::assistant_running(&w, &reward.target_player),
                );
                // 每日任务 kill progress (completion grants through the ledger).
                let today = crate::rewards::session::today(&w);
                if let Some(ctx) = crate::session::afk_requests::daily_context(&w, today) {
                    for completed in crate::afk::commissions::record_kill(
                        target,
                        &ctx,
                        &reward.npc_name,
                        reward.npc_class,
                        &reward.map_id,
                    ) {
                        tracing::info!(player = %reward.target_player, "{}", completed.message);
                    }
                }
                // 日志: only the actor's copy is kept; remote contributors log
                // in their own `advance_combat_reward`.
                crate::player_log::kill(target, &reward.npc_name, &reward.map_id, reward.exp);
            }
        }

        if let Some(actor) = script_players.get_mut(&player.name) {
            w.that_was(actor, killed.clone());
        }
        let source_script_before =
            has_death_script.then(|| w.source_death_scripts.snapshot_state());
        let mut source_outcome = crate::death_scripts::SourceDeathOutcome::default();
        if has_death_script {
            // `GiveItemToAll` traverses accepted links, not m_PlayerList and
            // not the broad web `online` projection. Preserve accept order;
            // pre-login links have no player name, while parked characters and
            // ownerless projections are excluded.
            let online_names = w
                .source_connection_snapshot()
                .players
                .into_iter()
                .map(|player| player.name)
                .collect::<Vec<_>>();
            // Activity death scripts use the same injected logical clock as
            // combat. This keeps production behavior unchanged while making
            // controlled test worlds exercise the real 12:00/20:00 windows
            // instead of whichever wall-clock minute the test happens to run.
            let clock = crate::death_scripts::SourceScriptClock::from_unix_ms(
                w.simulation_clock.unix_time_ms(),
            );
            // Remake rule: kills on an always-open treasure-cave map pay their
            // windowed rewards at any hour.
            let always_open_map = w.source_map_always_open(&player.map);
            let executions: Vec<(String, crate::death_scripts::SourceScriptEnvironment)> =
                script_owners
                    .into_iter()
                    .map(|owner| {
                        let party_members = w
                            .parties
                            .find_by_member(&owner)
                            .map(|party| party.present_ids())
                            .unwrap_or_default();
                        let guild = w.guilds.find_by_member(&owner);
                        let guild_name = guild.map(|guild| guild.name.clone());
                        let mut guild_members = guild
                            .map(|guild| guild.members.keys().cloned().collect::<Vec<_>>())
                            .unwrap_or_default();
                        guild_members.sort();
                        (
                            owner,
                            crate::death_scripts::SourceScriptEnvironment {
                                party_members,
                                online_names: online_names.clone(),
                                guild_name,
                                guild_members,
                                clock: Some(clock),
                                time_windows_always_open: always_open_map,
                            },
                        )
                    })
                    .collect();
            for (owner, environment) in executions {
                let outcome = {
                    let world = &mut *w;
                    let scripts = &mut world.source_death_scripts;
                    let items = &world.data.items;
                    scripts.execute(
                        &death_script,
                        &npc_name,
                        &owner,
                        &mut script_players,
                        &environment,
                        items,
                        crate::inventory::source_local_day(),
                        &mut rng,
                    )
                };
                source_outcome.merge(outcome);
            }
        }

        for (target, operations) in &source_outcome.operations {
            if target == &player.name {
                continue;
            }
            rewards
                .entry(target.clone())
                .or_insert_with(|| crate::world::CombatReward {
                    target_player: target.clone(),
                    map_id: player.map.clone(),
                    npc_name: npc_name.clone(),
                    npc_class,
                    pet_exp_calls: Vec::new(),
                    exp: 0,
                    numen: 0,
                    favor: 0,
                    honor: 0,
                    kill_credit: false,
                    fetch_on_kill: false,
                    script_operations: Vec::new(),
                    script_messages: Vec::new(),
                    message: String::new(),
                })
                .script_operations
                .extend(operations.clone());
        }
        for (target, messages) in &source_outcome.direct_messages {
            if target == &player.name {
                continue;
            }
            rewards
                .entry(target.clone())
                .or_insert_with(|| crate::world::CombatReward {
                    target_player: target.clone(),
                    map_id: player.map.clone(),
                    npc_name: npc_name.clone(),
                    npc_class,
                    pet_exp_calls: Vec::new(),
                    exp: 0,
                    numen: 0,
                    favor: 0,
                    honor: 0,
                    kill_credit: false,
                    fetch_on_kill: false,
                    script_operations: Vec::new(),
                    script_messages: Vec::new(),
                    message: String::new(),
                })
                .script_messages
                .extend(messages.clone());
        }
        let mut actor_after = script_players
            .remove(&player.name)
            .unwrap_or_else(|| player.clone());
        w.that_was(&mut actor_after, killed.by_script(&death_script));
        (
            rewards,
            deferred_drop_rolls,
            changed,
            actor_after,
            source_script_before,
            source_outcome,
            v3_actor_notices,
        )
    };
    crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |_, player| {
            *player = actor_after;
        })
    })
    .await;
    let leveled_up = player.level != actor_level_before;
    let actor_fetch = rewards
        .get(&player.name)
        .is_some_and(|reward| reward.fetch_on_kill);
    let fetch_maxima = {
        // A world job (stage 3a, `session::world_job`).
        let job_result = crate::session::world_job::run(world, player, |job_world, job_player| {
            crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
                let world = &mut *job_world;
                crate::equipment::recalculate_player(
                    player,
                    &world.data.items,
                    crate::inventory::source_local_day(),
                );
                crate::effects::clamp_player_resources(player, &world.data.skills);
                world.data.mounts.synchronize_player(player);
                let stats = if leveled_up {
                    crate::effects::refill_player_resources_to_effective_max(
                        player,
                        &world.data.skills,
                    )
                } else {
                    crate::effects::effective_player_stats(player, &world.data.skills)
                };
                [stats.life_max, stats.thew_max, stats.mana_max]
            })
        })
        .await;
        job_result
    };
    if actor_fetch {
        crate::session::world_job::run(world, player, |job_world, job_player| {
            crate::session::world_job::with_player(job_world, job_player, |_, player| {
                crate::effects::apply_equipment_fetch_with_maxima(player, fetch_maxima);
            })
        })
        .await;
    }
    let new_level = player.level;
    rewards.remove(&player.name);

    let actor_operations = source_outcome
        .operations
        .remove(&player.name)
        .unwrap_or_default();
    let actor_messages = source_outcome
        .direct_messages
        .remove(&player.name)
        .unwrap_or_default();
    let actor_gold_before = player.gold;
    let mut direct_events: Vec<S2cMsg> = wear_events;
    direct_events.extend(
        actor_messages
            .into_iter()
            .map(crate::death_scripts::ScriptLine::into_message),
    );
    if !v3_actor_notices.is_empty() {
        direct_events.extend(v3_actor_notices);
        direct_events.push(S2cMsg::GoldUpdate {
            gold: player.gold,
            store_gold: player.store_gold,
        });
    }
    let _ = actor_gold_before;
    let actor_pet_changed = player.inventory.equip[9] != actor_pet_before;
    if actor_pet_changed {
        direct_events.push(S2cMsg::Inventory {
            inv: player.inventory.clone(),
            gold: player.gold,
            store_gold: player.store_gold,
            item_gold: player.item_gold,
            cloth_appearance: player.cloth_appearance,
            weapon_appearance: player.weapon_appearance,
        });
        let before_level = actor_pet_before.as_ref().map_or(0, |pet| pet.pet_level);
        let after_level = player.inventory.equip[9]
            .as_ref()
            .map_or(0, |pet| pet.pet_level);
        if after_level > before_level {
            public_events.push(crate::pets::level_effect_message(
                player,
                rng.gen_range(1..=5),
            ));
            direct_events.push(S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: xlqy3_shared::tr!("恭喜『{}』的宠物升到了{}级", player.name, after_level),
            });
        }
    }
    if actor_operations.iter().any(|operation| {
        matches!(
            operation,
            crate::death_scripts::SourcePlayerOperation::GiveItem(_)
        )
    }) {
        direct_events.push(S2cMsg::Inventory {
            inv: player.inventory.clone(),
            gold: player.gold,
            store_gold: player.store_gold,
            item_gold: player.item_gold,
            cloth_appearance: player.cloth_appearance,
            weapon_appearance: player.weapon_appearance,
        });
    }
    if actor_operations.iter().any(|operation| {
        matches!(
            operation,
            crate::death_scripts::SourcePlayerOperation::AddFame(_)
        )
    }) {
        direct_events.push(S2cMsg::PkUpdate {
            pk: player.pk,
            honor: player.honor_v2,
            fame: player.fame,
            feud_lock_remaining_ms: if crate::social::is_feud_locked(player) {
                player.feud_lock_remaining_ms
            } else {
                0
            },
            is_red: crate::social::is_red_v2(player),
        });
    }

    public_events.push(S2cMsg::NpcChanged { npc: changed });
    // `NpcBeAttackBySpc` caps the hit at the remaining life (GameMain.cpp:
    // 4537-4539), so the applied killing damage is the life the client last
    // knew; `RecvNpcDie` shows it as the final hurt number (GameClient
    // GameMain.cpp:1513-1514).
    public_events.push(S2cMsg::NpcDied {
        id: target_id.to_string(),
        name: npc_name.clone(),
        drops: vec![],
        life_before_death: damage,
    });
    let remote_rewards = rewards
        .into_values()
        .filter(|reward| reward.target_player != player.name)
        .collect();

    Ok(Some(AttackResult {
        npc_name,
        killed: true,
        leveled_up,
        new_level,
        by_pet: is_pet_hit,
        action_result,
        direct_events,
        publication: Some(AttackPublication {
            map_id: player.map.clone(),
            target_id: target_id.to_string(),
            public_events,
            remote_rewards,
            deferred_drop_rolls,
            drop_x: target_x,
            drop_y: target_y,
            rollback_npc: Some(npc_before),
            source_script_before,
            source_world_messages: source_outcome.world_messages,
            source_spawns: source_outcome.spawns,
            source_logs: source_outcome.logs,
            source_runtime_errors: source_outcome.runtime_errors,
        }),
    }))
}

/// What the lethal hit captured from the NPC for its settlement.
#[derive(Debug)]
struct KillSnapshot {
    exp_reward: i64,
    npc_level: u8,
    drop_table: String,
    min_drop_count: u8,
    max_drop_count: u8,
    npc_class: u8,
    npc_type: u8,
    contributions: Vec<xlqy3_shared::models::NpcContribution>,
    changed: xlqy3_shared::models::NpcView,
}

/// Source `NpcBeKilled` state change, applied by the lethal hit itself.
fn mark_npc_killed(npc: &mut NpcInstance) -> KillSnapshot {
    npc.hp = 0;
    npc.state = EntityState::Dead;
    npc.death_effect_cleanup_pending = !npc.target_player.is_empty();
    npc.clear_target();
    npc.relive_timer = npc.template.respawn_secs;
    KillSnapshot {
        exp_reward: npc.template.exp_reward,
        npc_level: npc.template.level,
        drop_table: npc.template.drop_table.clone(),
        min_drop_count: npc.template.min_drop_count,
        max_drop_count: npc.template.max_drop_count,
        npc_class: npc.template.source_class,
        npc_type: npc.template.source_type,
        contributions: std::mem::take(&mut npc.contributions),
        changed: crate::world::npc_view(npc),
    }
}

#[derive(Debug)]
pub struct AttackResult {
    pub npc_name: String,
    pub killed: bool,
    pub leveled_up: bool,
    pub new_level: u8,
    pub(crate) by_pet: bool,
    pub action_result: S2cMsg,
    pub direct_events: Vec<S2cMsg>,
    pub(crate) publication: Option<AttackPublication>,
}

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
mod tests {
    use super::*;
    use rand::SeedableRng;
    use std::sync::Arc;

    #[test]
    fn boss_class_kills_name_the_npc_and_the_owner() {
        // Arrange
        let (npc, owner) = ("火麒麟", "勇者");

        // Act
        let boss = boss_kill_notice(2, npc, owner);
        let elite = boss_kill_notice(1, npc, owner);

        // Assert
        assert_eq!(boss.as_deref(), Some("『火麒麟』被『勇者』杀死了"));
        assert_eq!(elite, None);
    }

    fn owned_attack_npc(id: &str, name: &str, kind: EntityKind, x: u16, y: u16) -> NpcInstance {
        let template = NpcTemplate {
            name: name.to_string(),
            level: 80,
            life_max: 10_000,
            accuracy: 20_000,
            phys_atk: 500,
            ..NpcTemplate::default()
        };
        NpcInstance {
            id: id.to_string(),
            spawn_id: format!("spawn/{id}"),
            owner_name: String::new(),
            entity_kind: kind,
            chr_file: "/char/test.chr".into(),
            direction: 0,
            state: EntityState::Stand,
            interaction: xlqy3_shared::models::EntityInteraction::PassiveAttack,
            source_action: 1,
            anchor_x: x,
            anchor_y: y,
            has_anchor: true,
            home_x: x,
            home_y: y,
            provenance: Default::default(),
            template: Arc::new(template),
            element: xlqy3_shared::wu_xing::WuXing::None,
            hp: 10_000,
            x,
            y,
            relive_timer: 0,
            temporary_lifetime_secs: 0,
            ai_timer: 0,
            death_effect_cleanup_pending: false,
            effects: Default::default(),
            target_player: String::new(),
            target_kind: NpcTargetKind::Player,
            owned_target_id: String::new(),
            active_ai: false,
            contributions: Vec::new(),
        }
    }

    #[test]
    fn queued_owned_attack_actor_accepts_only_attack_or_reset_stand_for_the_same_target() {
        // Arrange.
        let mut summon = owned_attack_npc("summon/guard", "土魔", EntityKind::Summon, 1_000, 1_000);
        summon.owner_name = "守卫者".into();
        summon.owned_target_id = "npc/original-target".into();

        // Act / Assert: the emitted action and its next-pass reset are valid.
        summon.state = EntityState::Attack;
        assert!(matches_queued_owned_attack(
            &summon,
            "守卫者",
            "npc/original-target"
        ));
        summon.state = EntityState::Stand;
        assert!(matches_queued_owned_attack(
            &summon,
            "守卫者",
            "npc/original-target"
        ));

        // Act / Assert: movement, death, ownership changes, and target reuse
        // cannot consume an old queued event.
        summon.state = EntityState::Run;
        assert!(!matches_queued_owned_attack(
            &summon,
            "守卫者",
            "npc/original-target"
        ));
        summon.state = EntityState::Attack;
        summon.hp = 0;
        assert!(!matches_queued_owned_attack(
            &summon,
            "守卫者",
            "npc/original-target"
        ));
        summon.hp = 10_000;
        assert!(!matches_queued_owned_attack(
            &summon,
            "其他人",
            "npc/original-target"
        ));
        assert!(!matches_queued_owned_attack(
            &summon,
            "守卫者",
            "npc/reused-target"
        ));
    }

    #[tokio::test]
    async fn queued_owned_summon_hit_survives_the_next_world_pose_reset() {
        // Arrange: the world has already emitted the private attack event, then
        // its next one-second AI pass advanced the presentation pose to Stand.
        // Ownership, retained target, life, map, range, and collision remain valid.
        let map_id = "召唤结算竞态图";
        let owner_name = "召唤结算者";
        let summon_id = "summon/queued-hit";
        let target_id = "npc/queued-hit-target";
        let mut player = PlayerState {
            name: owner_name.into(),
            map: map_id.into(),
            level: 80,
            life: 10_000,
            life_max: 10_000,
            x: 1_000,
            y: 1_000,
            ..PlayerState::default()
        };
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map(map_id, 64, 64, vec![0; 64 * 64]);
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            passability,
            crate::mounts::MountCatalogue::default(),
        );
        let mut summon = owned_attack_npc(summon_id, "土魔", EntityKind::Summon, 1_000, 1_000);
        summon.owner_name = owner_name.into();
        summon.owned_target_id = target_id.into();
        summon.state = EntityState::Stand;
        let target = owned_attack_npc(target_id, "结算目标", EntityKind::Enemy, 1_040, 1_000);
        let mut map = crate::world::MapInstance::new(map_id.into());
        map.npcs.extend([summon, target]);
        world.maps.insert(map_id.into(), map);
        let world = crate::world::share(world);
        let attack = crate::world::OwnedSummonAttack {
            owner_name: owner_name.into(),
            map_id: map_id.into(),
            summon_id: summon_id.into(),
            target_id: target_id.into(),
            target_kind: EntityKind::Enemy,
            target_player: String::new(),
        };

        // Act.
        let result = process_owned_summon_attack(&attack, &mut player, &world)
            .await
            .expect("queued owned attack settlement");

        // Assert: a presentation-only pose transition cannot erase an attack
        // that the authoritative world already approved and delivered once.
        assert!(result.is_some());
        assert!(
            world.lease().await.maps[map_id]
                .find_npc(target_id)
                .unwrap()
                .hp
                < 10_000
        );
    }

    fn basic_attack_fixture(
        pk_mode: u8,
        player_level: u8,
    ) -> (PlayerState, crate::world::SharedWorld, String) {
        let map_id = "近战结算图";
        let target_id = "npc/basic-attack-target";
        let player = PlayerState {
            name: "近战者".into(),
            map: map_id.into(),
            level: player_level,
            life: 10_000,
            life_max: 10_000,
            phys_atk: 300,
            x: 1_000,
            y: 1_000,
            ..PlayerState::default()
        };
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map(map_id, 64, 64, vec![0; 64 * 64]);
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            passability,
            crate::mounts::MountCatalogue::default(),
        );
        let target = owned_attack_npc(target_id, "结算目标", EntityKind::Enemy, 1_040, 1_000);
        let mut map = crate::world::MapInstance::new(map_id.into());
        map.pk_mode = pk_mode;
        map.npcs.push(target);
        world.maps.insert(map_id.into(), map);
        (player, crate::world::share(world), target_id.to_string())
    }

    #[tokio::test]
    async fn an_early_second_basic_hit_is_dropped_and_extends_the_source_wait() {
        // Arrange
        let (mut player, world, target_id) = basic_attack_fixture(1, 80);
        let first = process_attack(
            &target_id,
            &mut player,
            &world,
            ActionKind::BasicAttack,
            "普通攻击",
        )
        .await
        .unwrap();
        assert!(first.is_some());

        // Act
        let second = process_attack(
            &target_id,
            &mut player,
            &world,
            ActionKind::BasicAttack,
            "普通攻击",
        )
        .await
        .unwrap();

        // Assert
        assert!(
            second.is_none(),
            "m_Check[9] drops a hit inside the same second"
        );
        assert_eq!(player.source_attack_check, 2, "the early hit adds a second");
    }

    #[test]
    fn the_physical_hit_check_reopens_after_its_source_seconds_elapse() {
        // Arrange
        let mut player = PlayerState {
            source_attack_check: 2,
            ..PlayerState::default()
        };

        // Act
        crate::effects::tick_player_effects(
            &mut player,
            &crate::skills::SkillCatalogue::default(),
            2,
        );

        // Assert
        assert_eq!(player.source_attack_check, 0);
        assert!(source_accept_physical_hit(&mut player));
    }

    #[tokio::test]
    async fn guild_arena_refuses_a_monster_more_than_ten_levels_away() {
        // Arrange
        let (mut player, world, target_id) = basic_attack_fixture(3, 69);

        // Act
        let result = process_attack(
            &target_id,
            &mut player,
            &world,
            ActionKind::BasicAttack,
            "普通攻击",
        )
        .await
        .unwrap();

        // Assert
        assert!(result.is_none());
        let world = world.lease().await;
        let npc = world.maps["近战结算图"].find_npc(&target_id).unwrap();
        assert_eq!(npc.hp, 10_000);
        assert!(npc.contributions.is_empty());
    }

    #[tokio::test]
    async fn guild_arena_allows_a_monster_within_ten_levels() {
        // Arrange
        let (mut player, world, target_id) = basic_attack_fixture(3, 70);

        // Act
        let result = process_attack(
            &target_id,
            &mut player,
            &world,
            ActionKind::BasicAttack,
            "普通攻击",
        )
        .await
        .unwrap();

        // Assert
        assert!(result.is_some());
    }

    #[tokio::test]
    async fn every_basic_hit_wears_the_equipped_weapon_and_reports_it() {
        // Arrange
        let (mut player, world, target_id) = basic_attack_fixture(1, 80);
        player.inventory.equip[7] = Some(xlqy3_shared::models::ItemSlot {
            name: "测试刀".into(),
            quantity: 1,
            kind: crate::equipment::SOURCE_ITEM_WEAPON,
            wear: 5,
            wear_max: 5,
            ..xlqy3_shared::models::ItemSlot::default()
        });

        // Act
        let result = process_attack(
            &target_id,
            &mut player,
            &world,
            ActionKind::BasicAttack,
            "普通攻击",
        )
        .await
        .unwrap()
        .unwrap();

        // Assert
        // An unknown definition has `伤害` 0, so every hit costs one point.
        assert_eq!(player.inventory.equip[7].as_ref().unwrap().wear, 4);
        assert!(result
            .direct_events
            .iter()
            .any(|event| matches!(event, S2cMsg::Inventory { .. })));
    }

    fn source_magic_npc(magic_level: u8) -> NpcInstance {
        let mut npc = owned_attack_npc("npc/magic", "万恶聚灵", EntityKind::Enemy, 1_000, 1_000);
        npc.template = Arc::new(NpcTemplate {
            magic_level,
            magic_atk: 2_000,
            ..(*npc.template).clone()
        });
        npc
    }

    fn source_skill_catalogue() -> crate::skills::SkillCatalogue {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        crate::skills::SkillCatalogue::load_required(&data).expect("required catalogue")
    }

    #[test]
    fn monster_magic_above_the_skill_cap_reads_init_and_still_does_magic_damage() {
        // Arrange: 怒雪狂暴 has 等级上限=5; 万恶聚灵 casts it at 法术等级=10.
        let npc = source_magic_npc(10);
        let player = PlayerState {
            level: 80,
            life: 100_000,
            life_max: 100_000,
            ..PlayerState::default()
        };
        let catalogue = source_skill_catalogue();

        // Act
        let resolved = resolve_npc_player_hit(
            &npc,
            &player,
            &catalogue,
            NpcAttackKind::Magic,
            "\\Skill\\怪物\\怒雪狂暴.txt",
            &mut rand::rngs::SmallRng::seed_from_u64(3),
        );

        // Assert: GetMagicLife with the [Init] row (no skill attack) and the
        // [Init] 攻击范围, not the one-point unknown-magic fallback.
        let (_, level) = resolved.skill.as_ref().expect("[Init] row");
        assert!(level.attack.is_none());
        assert_eq!(resolved.impact_range, 128);
        assert!(resolved.hit.is_miss || resolved.hit.damage > 1);
    }

    #[test]
    fn monster_magic_level_zero_uses_the_empty_zero_section() {
        // Arrange
        let catalogue = source_skill_catalogue();
        let template = catalogue
            .get_by_id("怪物/怒雪狂暴")
            .expect("selected skill");

        // Act
        let zero = crate::skills::npc_magic_runtime_level(template, 0);
        let one = crate::skills::npc_magic_runtime_level(template, 1);

        // Assert
        assert!(zero.attack.is_none());
        assert_eq!(one.attack.as_ref().map(|a| a.ice), Some(64));
    }

    #[test]
    fn damage_reduction_halves_a_monster_hit() {
        // Arrange
        let npc = owned_attack_npc("npc/hit", "减伤测试", EntityKind::Enemy, 1_000, 1_000);
        let plain = PlayerState {
            level: 80,
            life: 10_000,
            life_max: 10_000,
            ..PlayerState::default()
        };
        let mut covered = plain.clone();
        covered.perks.damage_reduce_pct = 50.0;
        let catalogue = crate::skills::SkillCatalogue::default();
        let hit = |player: &PlayerState| {
            let mut rng = rand::rngs::SmallRng::seed_from_u64(9);
            let kind = NpcAttackKind::Physical;
            resolve_npc_player_hit(&npc, player, &catalogue, kind, "", &mut rng).hit
        };

        // Act
        let [full, half] = [&plain, &covered].map(hit);

        // Assert
        assert!(full.damage > 10, "{}", full.damage);
        assert_eq!(half.damage, covered.perks.reduce(full.damage));
    }

    #[test]
    fn lifesteal_heals_a_share_of_the_damage_up_to_full_life() {
        // Arrange
        let mut player = PlayerState {
            life: 100,
            ..PlayerState::default()
        };
        player.perks.lifesteal_pct = 10.0;

        // Act
        let first = drain_life(&mut player, 500, 200);
        let after_first = player.life;
        let second = drain_life(&mut player, 5_000, 200);
        let third = drain_life(&mut player, 5_000, 200);

        // Assert
        assert_eq!((after_first, player.life), (150, 200));
        assert_eq!((first, second, third), (true, true, false));
    }

    #[test]
    fn full_dander_never_strengthens_the_defender() {
        // Arrange
        let npc = owned_attack_npc("npc/rage", "怒气测试", EntityKind::Enemy, 1_000, 1_000);
        let calm = PlayerState {
            level: 80,
            life: 10_000,
            life_max: 10_000,
            phys_def: 200,
            dander: 0,
            dander_max: 1_000,
            ..PlayerState::default()
        };
        let enraged = PlayerState {
            dander: 1_000,
            ..calm.clone()
        };
        let catalogue = crate::skills::SkillCatalogue::default();

        // Act
        let calm_hit = resolve_npc_player_hit(
            &npc,
            &calm,
            &catalogue,
            NpcAttackKind::Physical,
            "",
            &mut rand::rngs::SmallRng::seed_from_u64(9),
        );
        let enraged_hit = resolve_npc_player_hit(
            &npc,
            &enraged,
            &catalogue,
            NpcAttackKind::Physical,
            "",
            &mut rand::rngs::SmallRng::seed_from_u64(9),
        );

        // Assert
        assert_eq!(calm_hit.hit.damage, enraged_hit.hit.damage);
    }

    #[test]
    fn npc_magic_choice_draws_file_number_one_through_magic_count() {
        // Arrange
        let template = NpcTemplate {
            magic_count: 3,
            // 法术文件2 is absent in the source section.
            magic_files: vec!["\\Skill\\一.txt".into()],
            ..NpcTemplate::default()
        };
        let mut rng = rand::rngs::SmallRng::seed_from_u64(1);

        // Act
        let picks = (0..200)
            .map(|_| crate::world::source_npc_magic_file(&template, &mut rng))
            .collect::<Vec<_>>();

        // Assert
        let empty = picks.iter().filter(|file| file.is_empty()).count();
        assert!(
            empty > 100 && empty < 165,
            "two of three numbers are empty: {empty}"
        );
        assert!(picks.iter().any(|file| file == "\\Skill\\一.txt"));
    }

    #[test]
    fn source_task_drop_view_prefers_canonical_source_log() {
        let mut player = PlayerState::default();
        player.task_vars.insert("task_朱妮被劫".to_string(), 9);
        player
            .task_state
            .source_logs
            .insert("朱妮被劫".to_string(), 0);

        let values = source_drop_task_vars(&player);
        assert_eq!(values.get("task_朱妮被劫"), Some(&0));
    }

    #[test]
    fn shengdi_jue_raises_the_player_crit_rate_at_every_level() {
        // Arrange: the same roll sequence for every 圣地诀 level, so each
        // level's crits are a superset of the previous level's.
        const HITS: usize = 20_200;
        let catalogue = source_skill_catalogue();
        let template = catalogue
            .get_by_id("道家/剑术/002")
            .expect("圣地诀")
            .clone();
        let target = owned_attack_npc("npc/dummy", "木桩", EntityKind::Enemy, 1_000, 1_000);
        let mut crits_per_level = Vec::new();

        for level in 0..=template.max_level {
            let player = PlayerState {
                level: 80,
                phys_atk: 500,
                skills: vec![xlqy3_shared::models::SkillEntry {
                    skill_id: template.id.clone(),
                    name: template.name.clone(),
                    level,
                    exp: 0,
                    cooldown_ticks: 0,
                }].into(),
                ..PlayerState::default()
            };
            let attacker = effects::effective_player_stats(&player, &catalogue);
            let mut rng = rand::rngs::SmallRng::seed_from_u64(7);

            // Act
            let crits = (0..HITS)
                .filter(|_| {
                    resolve_effective_player_npc_hit(
                        &player,
                        attacker,
                        &target,
                        PrimaryDamage::Physical,
                        None,
                        &mut rng,
                    )
                    .is_crit
                })
                .count();
            crits_per_level.push(crits);
        }

        // Assert: GmRandom(0, 100) < 5 + 会心, i.e. (5 + level) / 101.
        for (level, pair) in crits_per_level.windows(2).enumerate() {
            assert!(
                pair[1] > pair[0],
                "level {} must crit more often than level {level}: {crits_per_level:?}",
                level + 1,
            );
        }
        for (level, &crits) in crits_per_level.iter().enumerate() {
            let p = (5 + level) as f64 / 101.0;
            let expected = HITS as f64 * p;
            let tolerance = 5.0 * (HITS as f64 * p * (1.0 - p)).sqrt();
            assert!(
                (crits as f64 - expected).abs() < tolerance,
                "level {level}: {crits} crits, expected about {expected:.0}",
            );
        }
    }

    #[test]
    fn player_to_npc_hit_uses_the_targets_source_dodge() {
        let mut player = PlayerState::default();
        player.level = 10;
        player.phys_atk = 1_000;
        player.accuracy = 0;

        let mut target = NpcTemplate {
            level: 10,
            life_max: 10_000,
            dodge: 20_000,
            ..NpcTemplate::default()
        };
        let mut rng = rand::rngs::SmallRng::seed_from_u64(42);
        let dodged = resolve_player_npc_physical_hit(&player, &target, &mut rng);
        assert_eq!(dodged.damage, 10);
        assert!(!dodged.is_miss);

        target.dodge = 0;
        let mut rng = rand::rngs::SmallRng::seed_from_u64(42);
        let undodged = resolve_player_npc_physical_hit(&player, &target, &mut rng);
        assert!(undodged.damage > dodged.damage);
    }

    #[test]
    fn reported_damage_is_capped_to_the_targets_current_life() {
        assert_eq!(source_applied_damage(500, 37), 37);
        assert_eq!(source_applied_damage(20, 37), 20);
    }

    #[test]
    fn team_activity_multiplies_only_the_capped_ordinary_reward_base() {
        assert_eq!(source_team_activity_exp(21, 0, 0, 8, 0), 21);
        assert_eq!(source_team_activity_exp(21, 0, 0, 8, 1), 21);
        assert_eq!(source_team_activity_exp(21, 0, 0, 2, 6), 42);
        assert_eq!(source_team_activity_exp(21, 0, 0, 8, 6), 126);

        // Persistent class-three boss: (321 - 300) * 2 + 300. The class
        // bonus comes after the activity multiplier.
        assert_eq!(source_team_activity_exp(321, 3, 0, 2, 6), 342);
        // Temporary/nonpersistent classed NPCs have no selected boss bonus.
        assert_eq!(source_team_activity_exp(21, 3, 1, 2, 6), 42);
    }

    #[test]
    fn web_professions_translate_to_the_source_primary_formula() {
        assert_eq!(
            source_skill_primary(Profession::Buddhist),
            PrimaryDamage::Physical
        );
        assert_eq!(
            source_skill_primary(Profession::Scholar),
            PrimaryDamage::Magical
        );
        assert_eq!(
            source_skill_primary(Profession::Taoist),
            PrimaryDamage::Magical
        );
    }

    #[test]
    fn player_and_npc_secondary_channels_reach_runtime_resolution() {
        let mut player = PlayerState::default();
        player.level = 10;
        player.phys_atk = 100;
        player.accuracy = 0;
        player.fire_atk = 50;
        let target = NpcTemplate {
            level: 10,
            life_max: 10_000,
            phys_def: 0,
            fire_def: 10,
            ..NpcTemplate::default()
        };
        let mut rng = rand::rngs::mock::StepRng::new(100, 0);
        let hit = resolve_player_npc_physical_hit(&player, &target, &mut rng);
        assert!(
            hit.damage == 90 || hit.damage == 140,
            "damage={}",
            hit.damage
        );
    }

    #[test]
    fn magical_percent_skill_keeps_signed_primary_and_flat_fire_values() {
        let mut player = PlayerState::default();
        player.profession = Profession::Taoist;
        player.level = 10;
        player.magic_atk = 200;
        player.accuracy = 0;
        player.fire_atk = 10;
        let target = NpcTemplate {
            level: 10,
            life_max: 10_000,
            fire_def: 5,
            ..NpcTemplate::default()
        };
        let skill = SkillDamage {
            attack: DamageChannels {
                magical: -60,
                fire: 30,
                ..DamageChannels::default()
            },
            percent: true,
        };
        let mut rng = rand::rngs::mock::StepRng::new(100, 0);
        let hit = resolve_player_npc_hit(
            &player,
            &target,
            source_skill_primary(player.profession),
            Some(skill),
            &mut rng,
        );
        assert!(
            hit.damage == 75 || hit.damage == 115,
            "damage={}",
            hit.damage
        );
    }

    #[test]
    fn calibrated_combat_wear_prevents_high_damage_crits_from_breaking_weapons_too_fast() {
        assert_eq!(calibrated_combat_wear_life(50_000, 2_400, 12), 200);
        assert_eq!(calibrated_combat_wear_life(80, 2_400, 12), 80);

        let cat = crate::items::ItemCatalogue::load(
            &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data"),
        )
        .expect("items");
        let mut player = PlayerState::default();
        let wep = cat.new_slot("幽冥剑", 1).expect("幽冥剑");
        let start_wear = wep.wear;
        player.inventory.equip[7] = Some(wep);
        for _ in 0..10 {
            let out = apply_source_weapon_wear(&mut player, &cat, 50_000);
            assert!(!out.broke);
        }
        let after_10 = player.inventory.equip[7].as_ref().unwrap().wear;
        assert!(
            start_wear - after_10 <= 1,
            "10 huge 50k hits must lose at most 1 wear point (lost {})",
            start_wear - after_10
        );
    }
}
