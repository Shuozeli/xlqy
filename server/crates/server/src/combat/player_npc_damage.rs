use super::kill_settlement::mark_npc_killed;
use super::npc_summon_hits::{resolve_effective_player_npc_hit, resolve_owned_summon_npc_hit};
use super::rules::{drain_life, source_applied_damage, source_skill_primary, weapon_wear_events};
use super::*;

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
pub(super) fn is_ranked_boss(npc: &NpcInstance) -> bool {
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
    super::kill_settlement::settle_npc_kill(
        super::kill_settlement::NpcKillContext {
            target_id,
            actor_pet_before,
            damage,
            npc_name,
            target_x,
            target_y,
            npc_before,
            death_script,
            kill_snapshot,
            is_pet_hit,
            action_result,
            wear_events,
            public_events,
        },
        player,
        world,
        &mut rng,
    )
    .await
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

