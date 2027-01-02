use super::*;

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

