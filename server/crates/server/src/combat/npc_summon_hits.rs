use super::rules::{
    npc_attack_channels, source_skill_id, source_skill_primary,
};
use super::*;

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


#[cfg(test)]
pub(super) fn resolve_player_npc_hit(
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

pub(super) fn npc_effective_defence(target: &NpcInstance) -> DamageChannels {
    DamageChannels {
        physical: target.template.phys_def + target.effects.values[effects::VALUE_LOWER_DEFEND],
        magical: target.template.magic_def + target.effects.values[effects::VALUE_MAGIC_DEFEND],
        fire: target.template.fire_def,
        lightning: target.template.lightning_def,
        ice: target.template.ice_def,
        poison: target.template.poison_def,
    }
}

pub(super) fn resolve_effective_player_npc_hit(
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

pub(super) fn resolve_owned_summon_npc_hit(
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

pub(super) fn resolve_owned_summon_player_hit(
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


#[cfg(test)]
pub(super) fn resolve_player_npc_physical_hit(
    player: &PlayerState,
    target: &NpcTemplate,
    rng: &mut impl Rng,
) -> HitResult {
    resolve_player_npc_hit(player, target, PrimaryDamage::Physical, None, rng)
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

