use super::*;

/// Apply a player hit through the victim's authenticated session. This keeps
/// both death punishment and public combat packets behind the victim's CAS
/// commit, matching the synchronous source order without cross-session state
/// mutation.
#[cfg(test)]
pub(crate) async fn advance_pvp_hit(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    hit: crate::world::PvpHit,
) -> Result<Vec<S2cMsg>> {
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            advance_pvp_hit_in(account, revision, player, job_world, _storage_url, hit)
        })
    })
    .await
}

/// [`advance_pvp_hit`] on the world itself (inside a world job).
pub(crate) fn advance_pvp_hit_in(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    _storage_url: &str,
    hit: crate::world::PvpHit,
) -> Result<Vec<S2cMsg>> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    if hit.target_player != player.name
        || hit.map_id != player.map
        || player.dead
        || player.life <= 0
        || crate::source_flags::active(player, crate::source_flags::HIDE)
    {
        return Ok(Vec::new());
    }

    let (attacker, attacker_id, map_pk_mode, same_party, rules, player_stats, skill_effect) = {
        let Some(attacker) = world
            .online
            .get(&hit.attacker_name)
            .filter(|attacker| attacker.map == player.map && !attacker.dead)
            .cloned()
        else {
            return Ok(Vec::new());
        };
        let target_id = crate::world::player_entity_id(&player.name);
        let attacker_id = hit.attacker_entity_id.clone();
        let current_target = match &hit.source {
            crate::world::PvpHitSource::Basic => {
                if attacker_id != crate::world::player_entity_id(&attacker.name) {
                    return Ok(Vec::new());
                }
                match world.validate_basic_player_target(
                    &player.map,
                    attacker.x,
                    attacker.y,
                    &target_id,
                ) {
                    Ok(target) => Some(target),
                    Err(_) => return Ok(Vec::new()),
                }
            }
            crate::world::PvpHitSource::Owned => {
                let Some(map) = world.maps.get(&player.map) else {
                    return Ok(Vec::new());
                };
                // Pets (TYPE_PET) and summons (TYPE_SMN) both hit players for
                // their owner (`RecvSpcBeAttack`, GameMain.cpp:4688-4729).
                let Some(summon) = map.find_npc(&attacker_id).filter(|summon| {
                    crate::combat::matches_queued_owned_attack(summon, &attacker.name, &target_id)
                        && summon.x == hit.attacker_x
                        && summon.y == hit.attacker_y
                }) else {
                    return Ok(Vec::new());
                };
                let Some(target) = world.online.get(&player.name).filter(|target| {
                    target.map == player.map
                        && !target.dead
                        && target.life > 0
                        && summon.x.abs_diff(target.x) <= crate::world::SOURCE_OWNED_ATTACK_X
                        && summon.y.abs_diff(target.y) <= crate::world::SOURCE_OWNED_ATTACK_Y
                        && world.data.passability.is_segment_passable(
                            &player.map,
                            summon.x,
                            summon.y,
                            target.x,
                            target.y,
                            summon.template.flying,
                        )
                }) else {
                    return Ok(Vec::new());
                };
                Some(target)
            }
            // The world tick already resolved the `DelSpcHurt` geometry;
            // a rebound has no geometry.
            crate::world::PvpHitSource::Skill { .. } | crate::world::PvpHitSource::Rebound => None,
        };
        if current_target.is_some_and(|current_target| {
            current_target.x != player.x
                || current_target.y != player.y
                || current_target.life != player.life
                || current_target.dead != player.dead
        }) {
            return Ok(Vec::new());
        }
        let map_pk_mode = world.maps.get(&player.map).map_or(1, |map| map.pk_mode);
        let same_party = world.players_share_party(&player.name, &attacker.name);
        let skill_effect = match &hit.source {
            crate::world::PvpHitSource::Skill {
                skill_id,
                level,
                learned_level,
            } => world
                .data
                .skills
                .get_by_id(skill_id)
                .cloned()
                .map(|template| (template, (**level).clone(), *learned_level)),
            _ => None,
        };
        let player_stats = crate::effects::effective_player_stats(player, &world.data.skills);
        (
            attacker,
            attacker_id,
            map_pk_mode,
            same_party,
            world.data.pk_rules,
            player_stats,
            skill_effect,
        )
    };
    // The single PvP damage gate: hide, `IsCanPk`, life, 护身符.
    if !crate::combat::can_damage(
        &attacker,
        crate::combat::SkillDamageTarget::Player {
            victim: player,
            relation: crate::combat::PvpRelation {
                map_pk_mode,
                same_party,
                rules: &rules,
            },
        },
    ) {
        return Ok(Vec::new());
    }
    let magical = matches!(hit.source, crate::world::PvpHitSource::Skill { .. });
    // A blow that misses is a fight too: nobody leaves it by 回城卷轴.
    let now_ms = world.simulation_clock.unix_time_ms();
    world.travel.blow(&player.name, &attacker.name, now_ms);
    if rules.feud_or_red(&attacker)
        && !rules.feud_or_red(player)
        && !crate::social::is_mutual_duel(&attacker, player)
        && map_pk_mode <= 2
    {
        world.record_feud_attack(&attacker.name, &player.name, now_ms);
    }

    let before = player.clone();
    // `DelSpcHurt` runs `SetSpcStateEffect(Spc, Skill, FALSE)` before the
    // `SpcBeAttackByMpc` damage.
    if let Some((template, level, learned_level)) = &skill_effect {
        crate::effects::apply_npc_skill_to_player(
            player,
            &world.data.skills,
            template,
            level,
            *learned_level,
        );
    }
    let applied = if hit.is_miss {
        crate::effects::AppliedPlayerDamage::default()
    } else {
        player.effects.values[crate::effects::VALUE_SUCK] = hit.shield_remaining.max(0);
        crate::effects::apply_damage_to_player_with_maxima(
            player,
            hit.damage,
            player_stats.life_max,
            player_stats.dander_max,
        )
    };
    // Source SpcBeAttackByMpc: SubEquipWear(Spc, Life) on the victim's armour
    // with the clamped hit (GameMain.cpp:4995).
    let pvp_armour_wear = if hit.is_miss {
        crate::equipment::WeaponWearOutcome::default()
    } else {
        let world_guard = &mut *world;
        crate::combat::apply_source_armour_wear(
            player,
            &world_guard.data.items,
            applied.requested,
            false,
        )
    };
    let died = applied.killed;
    // `RecvSpcBeAttack` / `DelSpcHurt`: rebound (`EFFECT_REBOUND_ATTACK` for
    // physical, `EFFECT_REBOUND_MAGIC` for skills) goes back to the attacking
    // player through `SpcBeAttackByMpc`; a physical hit also runs the fixed
    // life/mana recovery. A rebound never rebounds, and no owned magic hits
    // players, so summon magic never reflects (design §7 Q2).
    let reaction =
        if hit.is_miss || died || matches!(hit.source, crate::world::PvpHitSource::Rebound) {
            crate::effects::OnHitReaction::default()
        } else {
            crate::effects::apply_on_hit_reaction(
                player,
                &world.data.skills,
                applied.requested,
                magical,
            )
        };
    let knocked_off_mount = !died
        && knock_off_mount_after_hit_in(
            player,
            before.life,
            world,
            &mut rand::rngs::SmallRng::from_entropy(),
        );
    let mut penalty = crate::death::DeathPenalty::default();
    let mut honor_gain = 0;
    let mut arena_exp = 0;
    let mut hostile_death = false;
    let mut enemy_added = false;
    if died {
        crate::death::enter_death_state(player);
        let killer = xlqy3_shared::player_log::KILLER_PLAYER;
        crate::player_log::killed_by(player, &attacker.name, killer);
        clear_basic_attack(player);
        // `SpcBeAttackByMpc` death order (GameMain.cpp:5035-5099): the
        // killer's PK value, the personal-arena return, then the hostile
        // branch. A mutual 切磋 death skips all criminal accounting (§7 Q1).
        let is_self_defense = world.is_self_defense_kill(&attacker.name, &before.name, now_ms);
        if crate::social::kill_gains_honor_with_defense(
            &attacker,
            &before,
            map_pk_mode,
            &rules,
            is_self_defense,
        ) {
            honor_gain = crate::social::FEUD_KILL_HONOR;
        }
        arena_exp = crate::social::arena_kill_exp(&before, map_pk_mode);
        hostile_death =
            crate::social::pvp_death_is_hostile(&before, &attacker, map_pk_mode, &rules);
        if hostile_death {
            enemy_added = crate::social::record_enemy(player, &attacker.name);
            if crate::social::pvp_death_is_punished(&before, &attacker, map_pk_mode, &rules) {
                let by_whom = Cause::of(Kind::Death, &player.map).and(&attacker.name);
                let cause = world.because(player, by_whom);
                penalty = crate::death::apply_pvp_death_penalty(
                    player,
                    rules.allow_feud,
                    map_pk_mode,
                    world.trading.unlocked(player) || rules.is_red(&before),
                    || rand::random::<u8>() % 5,
                );
                world.because_no_more(player, cause);
            }
        }
        crate::equipment::recalculate_player(
            player,
            &world.data.items,
            crate::inventory::source_local_day(),
        );
        crate::effects::clamp_player_resources(player, &world.data.skills);
        world.data.mounts.synchronize_player(player);
    }

    let death_dialogue_start = if died {
        match begin_source_player_death_dialogue_in(player, world) {
            Ok(started) => Some(started),
            Err(error) => {
                restore_authenticated_player_in(player, &before, world);
                return Err(error).context("selected source PvP-death dialogue failed");
            }
        }
    } else {
        None
    };
    let death_task_messages = if let Some((_, advance)) = death_dialogue_start.as_ref() {
        task_mutation_messages_in(player, world, &advance.effects)
    } else {
        Vec::new()
    };

    world.snapshot_player_nonblocking(account, revision, player);
    let death_dialogue = if let Some((mut publication, advance)) = death_dialogue_start {
        publication.synchronize_durable_variables(player);
        publication.publish_in(world);
        Some(advance)
    } else {
        None
    };

    let target_id = crate::world::player_entity_id(&player.name);
    let attack = S2cMsg::ActionResult {
        kind: hit.action_kind,
        result: if hit.is_miss {
            ActionResultKind::Miss
        } else if died {
            ActionResultKind::Killed
        } else {
            ActionResultKind::Hit
        },
        actor_id: attacker_id.clone(),
        target_id: target_id.clone(),
        ability: hit.ability,
        actor_x: hit.attacker_x,
        actor_y: hit.attacker_y,
        target_x: player.x,
        target_y: player.y,
        direction: hit.direction,
        damage: applied.requested,
        target_life: player.life,
        target_life_max: player_stats.life_max,
        critical: hit.critical,
        item_name: String::new(),
        quantity: 0,
        map_id: player.map.clone(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    };
    let legacy_hit = S2cMsg::PlayerHit {
        target: player.name.clone(),
        attacker: attacker.name.clone(),
        damage: applied.requested,
        element: hit.element,
        is_crit: hit.critical,
        is_miss: hit.is_miss,
    };
    let death = died.then(|| S2cMsg::ActionResult {
        kind: ActionKind::Death,
        result: ActionResultKind::Killed,
        actor_id: target_id,
        target_id: attacker_id,
        ability: String::new(),
        actor_x: player.x,
        actor_y: player.y,
        target_x: hit.attacker_x,
        target_y: hit.attacker_y,
        direction: 0,
        damage: 0,
        target_life: 0,
        target_life_max: player_stats.life_max,
        critical: false,
        item_name: String::new(),
        quantity: 0,
        map_id: player.map.clone(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    });

    let mut appeared_items = Vec::new();
    world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            if died {
                world.clear_owned_summon_target_on_owner_death(&player.name, &player.map);
                world.remove_player_contributions_on_death(&player.name, &player.map);
            }
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            let team_update = world.sync_party_player_projection(player);
            let player_view = crate::world::player_view(player, &world.data);
            let victim_account = world
                .process_player_account(&player.name)
                .unwrap_or_default()
                .to_owned();
            let red_victim_drop = rules.is_red(&before);
            if let Some(map) = world.maps.get_mut(&player.map) {
                let mut rng = rand::thread_rng();
                for item in &penalty.dropped {
                    let x = (i32::from(player.x) + rand::Rng::gen_range(&mut rng, -64..=64))
                        .clamp(0, i32::from(u16::MAX)) as u16;
                    let y = (i32::from(player.y) + rand::Rng::gen_range(&mut rng, -32..=32))
                        .clamp(0, i32::from(u16::MAX)) as u16;
                    let id = if red_victim_drop {
                        map.drop_pvp_item_with_rng(
                            item.clone(),
                            x,
                            y,
                            attacker.name.clone(),
                            victim_account.clone(),
                            &mut rng,
                        )
                    } else {
                        map.drop_item_with_rng(item.clone(), x, y, String::new(), &mut rng)
                    };
                    let floor = map
                        .floor_items
                        .iter()
                        .rev()
                        .find(|floor| floor.id == id)
                        .expect("new player-death floor item");
                    appeared_items.push(crate::world::floor_item_view(floor));
                }
                map.broadcast(attack.clone());
                map.broadcast(legacy_hit.clone());
                if let Some(death) = &death {
                    map.broadcast(death.clone());
                }
                map.broadcast(S2cMsg::NpcChanged { npc: player_view });
                for item in &appeared_items {
                    map.broadcast(S2cMsg::FloorItem {
                        item: item.clone(),
                        appeared: true,
                    });
                }
            }
            if let Some(team_update) = team_update {
                publish_private_team_message(&world, "", &team_update);
            }

            if reaction.reflected_damage > 0 {
                world.mailboxes.combat.post(
                    &attacker.name,
                    crate::world::CombatSessionEvent::PlayerHit(crate::world::PvpHit {
                        target_player: attacker.name.clone(),
                        attacker_name: player.name.clone(),
                        attacker_entity_id: crate::world::player_entity_id(&player.name),
                        map_id: player.map.clone(),
                        action_kind: hit.action_kind,
                        ability: String::new(),
                        attacker_x: player.x,
                        attacker_y: player.y,
                        direction: crate::movement::source_direction_from_vector(
                            i32::from(attacker.x) - i32::from(player.x),
                            i32::from(attacker.y) - i32::from(player.y),
                        ),
                        damage: reaction.reflected_damage,
                        shield_remaining: attacker.effects.values[crate::effects::VALUE_SUCK]
                            .max(0),
                        critical: false,
                        is_miss: false,
                        element: hit.element,
                        source: crate::world::PvpHitSource::Rebound,
                    }),
                );
            }
            if died {
                // `AddSpcHonor(Mpc, 1)` is owned by the killer's session.
                if honor_gain != 0 {
                    world.mailboxes.remote_recall.post(
                        &attacker.name,
                        crate::world::RemoteRecallSessionEvent::PvpKill(
                            crate::world::PvpKillCredit {
                                killer: attacker.name.clone(),
                                victim: player.name.clone(),
                                map_id: player.map.clone(),
                                honor: honor_gain,
                            },
                        ),
                    );
                }
                // Personal arena: `AddSpcExp(Mpc, Exp)` and a world announcement.
                if arena_exp > 0 {
                    world.mailboxes.combat.post(
                        &attacker.name,
                        crate::world::CombatSessionEvent::Reward(crate::world::CombatReward {
                            target_player: attacker.name.clone(),
                            map_id: player.map.clone(),
                            npc_name: player.name.clone(),
                            npc_class: 0,
                            pet_exp_calls: Vec::new(),
                            exp: arena_exp,
                            numen: 0,
                            favor: 0,
                            honor: 0,
                            kill_credit: false,
                            fetch_on_kill: false,
                            script_operations: Vec::new(),
                            script_messages: Vec::new(),
                            boss_items: Vec::new(),
                            message: String::new(),
                        }),
                    );
                    pvp::celebrate_to_world(
                        &mut *world,
                        xlqy3_shared::tr!(
                            "『{}』在比武中战胜『{}』，获得{}经验",
                            attacker.name,
                            player.name,
                            arena_exp
                        )
                        .to_string(),
                    );
                }
                if hostile_death {
                    pvp::publish_kill_notices(&world, player, &attacker.name);
                }
            }
        })
    });

    let mut direct = vec![attack, legacy_hit];
    if let Some(death) = death {
        direct.push(death);
        if hostile_death {
            direct.push(xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!(
                "你被『{}』杀死了",
                attacker.name
            )));
        }
    }
    if enemy_added {
        direct.push(friend_relations_message(player));
    }
    if knocked_off_mount {
        direct.push(mount_appearance(player, &world.data));
    }
    direct.push(state_update_with(player, &world.data));
    if pvp_armour_wear.durability_changed && !died {
        direct.push(inventory_update(player));
    }
    if died {
        direct.push(attr_update_with(player, &world.data));
        direct.push(S2cMsg::Inventory {
            inv: player.inventory.clone(),
            gold: player.gold,
            store_gold: player.store_gold,
            item_gold: player.item_gold,
            cloth_appearance: player.cloth_appearance,
            weapon_appearance: player.weapon_appearance,
        });
        if let Some(advance) = death_dialogue {
            direct.extend(advance.presentation_messages);
            if let Some(message) = advance.message {
                direct.push(message);
            }
            direct.extend(death_task_messages);
            if advance.mutated {
                direct.push(crate::task_state::snapshot(player, &world.data));
            }
        }
    }
    Ok(direct)
}

pub(crate) async fn advance_combat_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    event: crate::world::CombatSessionEvent,
) -> Result<Vec<S2cMsg>> {
    match event {
        crate::world::CombatSessionEvent::Reward(reward) => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    advance_combat_reward_in(
                        account,
                        revision,
                        player,
                        job_world,
                        storage_url,
                        reward,
                    )
                })
            })
            .await
        }
        crate::world::CombatSessionEvent::PlayerHit(hit) => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    advance_pvp_hit_in(account, revision, player, job_world, storage_url, hit)
                })
            })
            .await
        }
        crate::world::CombatSessionEvent::OwnedSummonAttack(attack) => {
            advance_owned_summon_attack(account, revision, player, world, storage_url, attack).await
        }
        crate::world::CombatSessionEvent::PlayerSkillEffect(effect) => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    advance_player_skill_effect_in(
                        account,
                        revision,
                        player,
                        job_world,
                        storage_url,
                        effect,
                    )
                })
            })
            .await
        }
    }
}

pub(super) fn advance_player_skill_effect_in(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    _storage_url: &str,
    effect: crate::world::PlayerSkillEffect,
) -> Result<Vec<S2cMsg>> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    if effect.target_player != player.name
        || effect.map_id != player.map
        || effect.learned_level == 0
    {
        return Ok(Vec::new());
    }
    let (template, level, function, pk_mode, life_max) = {
        let Some(template) = world.data.skills.get_by_id(&effect.skill_id).cloned() else {
            return Ok(Vec::new());
        };
        let Some(function) = crate::skills::source_skill_function(&template) else {
            return Ok(Vec::new());
        };
        if !matches!(
            function,
            crate::skills::SourceSkillFunction::Enhance
                | crate::skills::SourceSkillFunction::Recover
                | crate::skills::SourceSkillFunction::Relive
                | crate::skills::SourceSkillFunction::Turn
        ) {
            return Ok(Vec::new());
        }
        let Some(level) = template
            .levels
            .get(usize::from(effect.learned_level.saturating_sub(1)))
            .cloned()
        else {
            return Ok(Vec::new());
        };
        let pk_mode = world.maps.get(&player.map).map_or(1, |map| map.pk_mode);
        let life_max = crate::effects::effective_player_stats(player, &world.data.skills).life_max;
        (template, level, function, pk_mode, life_max)
    };
    if (function == crate::skills::SourceSkillFunction::Relive) != player.dead {
        return Ok(Vec::new());
    }

    let before = player.clone();
    let changed = if function == crate::skills::SourceSkillFunction::Relive {
        let revived = crate::death::revive_on_site_with_life_max(
            player,
            crate::death::REVIVE_OTHER_PLAYER,
            pk_mode,
            true,
            life_max,
        )
        .is_ok();
        if revived {
            crate::effects::record_received_skill(
                &mut player.effects,
                &template.id,
                effect.learned_level,
                i32::from(level.timing.duration),
            );
        }
        revived
    } else {
        crate::effects::apply_incoming_player_skill(
            player,
            &world.data.skills,
            &template,
            &level,
            effect.learned_level,
        )
    };
    if !changed {
        return Ok(Vec::new());
    }

    let before_durable = serde_json::to_vec(&before)?;
    let after_durable = serde_json::to_vec(&*player)?;
    if before_durable != after_durable {
        world.snapshot_player_nonblocking(account, revision, player);
    }

    let mut lifecycle_messages = Vec::new();
    world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| -> anyhow::Result<_> {
            Ok({
                if world.online.contains_key(&player.name) {
                    world.online.insert(player.name.clone(), player.clone());
                }
                if function == crate::skills::SourceSkillFunction::Relive {
                    if let Some(mut dialogue) = world.task_dialogues.get(&player.name).cloned() {
                        let ended = dialogue.abort_for_authoritative_lifecycle()?;
                        world.task_dialogues.remove(&player.name);
                        world.client_script_variables.insert(
                            player.name.clone(),
                            dialogue.connection_client_variables().clone(),
                        );
                        if let Some(active) = world.owners.linked.get_mut(&player.name) {
                            active.screen_fade = dialogue.connection_screen_fade().clone();
                            active.dialogue_selection = dialogue.connection_compact_selection();
                        }
                        lifecycle_messages.extend(ended.presentation_messages);
                        lifecycle_messages.extend(ended.message);
                    }
                }
                let team_update = world.sync_party_player_projection(player);
                if crate::world::player_view(&before, &world.data)
                    != crate::world::player_view(player, &world.data)
                {
                    if let Some(map) = world.maps.get(&player.map) {
                        map.broadcast(S2cMsg::NpcChanged {
                            npc: crate::world::player_view(player, &world.data),
                        });
                    }
                }
                if let Some(team_update) = team_update {
                    publish_private_team_message(&world, "", &team_update);
                }
            })
        })
    })?;
    lifecycle_messages.push(state_update_with(player, &world.data));
    Ok(lifecycle_messages)
}

pub(super) async fn advance_owned_summon_attack(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    attack: crate::world::OwnedSummonAttack,
) -> Result<Vec<S2cMsg>> {
    if attack.target_kind != EntityKind::Enemy
        || !attack.target_player.is_empty()
        || attack.owner_name != player.name
        || attack.map_id != player.map
        || player.dead
    {
        return Ok(Vec::new());
    }
    let before = player.clone();
    let before_durable = serde_json::to_vec(player)?;
    let Some(mut result) =
        crate::combat::process_owned_summon_attack(&attack, player, world).await?
    else {
        return Ok(Vec::new());
    };
    let mut publication = result
        .publication
        .take()
        .expect("an accepted summon hit owns a deferred publication");
    let moon_box_recheck = if result.killed {
        match world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                run_moon_box_kill_recheck_in(player, job_world, &result.npc_name)
            })
        })
        .await
        {
            Ok(advance) => advance,
            Err(error) => {
                publication.rollback(world).await;
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        restore_authenticated_player_in(player, &before, job_world)
                    })
                })
                .await;
                return Err(error);
            }
        }
    } else {
        None
    };
    if let Some(advance) = &moon_box_recheck {
        for message in moon_box_recheck_public_messages(advance) {
            publication.push_public_event(message);
        }
    }

    let mut extra_publications: Vec<crate::combat::AttackPublication> = Vec::new();
    let mut splash_direct = Vec::new();
    let mut splash_killed = false;
    let pet_hit_landed = result.by_pet
        && matches!(
            &result.action_result,
            S2cMsg::ActionResult {
                result: ActionResultKind::Hit | ActionResultKind::Killed,
                damage,
                ..
            } if *damage > 0
        );
    if pet_hit_landed {
        let splash_results = match crate::combat::splash(&result.action_result, player, world).await
        {
            Ok(results) => results,
            Err(error) => {
                publication.rollback(world).await;
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        restore_authenticated_player_in(player, &before, job_world)
                    })
                })
                .await;
                return Err(error);
            }
        };
        for mut splash in splash_results {
            let mut pub_entry = splash.publication.take();
            let splash_recheck = if splash.killed {
                splash_killed = true;
                match world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        run_moon_box_kill_recheck_in(player, job_world, &splash.npc_name)
                    })
                })
                .await
                {
                    Ok(advance) => advance,
                    Err(error) => {
                        if let Some(p) = pub_entry.take() {
                            p.rollback(world).await;
                        }
                        for p in extra_publications {
                            p.rollback(world).await;
                        }
                        publication.rollback(world).await;
                        world_job::run(world, player, |job_world, job_player| {
                            world_job::with_player(job_world, job_player, |job_world, player| {
                                restore_authenticated_player_in(player, &before, job_world)
                            })
                        })
                        .await;
                        return Err(error);
                    }
                }
            } else {
                None
            };
            if let Some(advance) = &splash_recheck {
                if let Some(p) = pub_entry.as_mut() {
                    for message in moon_box_recheck_public_messages(advance) {
                        p.push_public_event(message);
                    }
                }
            }
            splash_direct.push(splash.action_result);
            splash_direct.append(&mut splash.direct_events);
            if let Some(advance) = &splash_recheck {
                let task_data = world_job::on_world(world, |job_world| {
                    std::sync::Arc::clone(&job_world.data)
                })
                .await;
                splash_direct.extend(moon_box_recheck_direct_messages(
                    player, &task_data, advance,
                ));
            }
            if splash.leveled_up {
                splash_direct.push(S2cMsg::LevelUp {
                    level: splash.new_level,
                    base_pts: player.base_pts,
                });
                splash_direct.push(
                    world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |job_world, player| {
                            crate::session::level_effect::publish_player_level_effect_in(
                                player, job_world,
                            )
                        })
                    })
                    .await,
                );
            }
            extra_publications.extend(pub_entry);
        }
    }

    let after_durable = match serde_json::to_vec(player) {
        Ok(after) => after,
        Err(error) => {
            for p in extra_publications {
                p.rollback(world).await;
            }
            publication.rollback(world).await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    restore_authenticated_player_in(player, &before, job_world)
                })
            })
            .await;
            return Err(error.into());
        }
    };
    if after_durable != before_durable {
        // A world job (stage 3a-5, `session::world_job`).
        let job_result = world_job::on_world(world, |job_world| {
            let world = &mut *job_world;
            world.snapshot_player_nonblocking(account, revision, player);
            synchronize_source_client_variables(&mut *world, player);
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            {
                if player.inventory.equip[9] != before.inventory.equip[9] {
                    world.sync_owned_pet(player);
                }
            }
        })
        .await;
        job_result
    }

    let mut direct = vec![state_update(player, world).await];
    direct.append(&mut result.direct_events);
    if let Some(advance) = &moon_box_recheck {
        let task_data =
            world_job::on_world(world, |job_world| std::sync::Arc::clone(&job_world.data)).await;
        direct.extend(moon_box_recheck_direct_messages(
            player, &task_data, advance,
        ));
    }
    if result.killed && result.leveled_up {
        direct.push(S2cMsg::LevelUp {
            level: result.new_level,
            base_pts: player.base_pts,
        });
        direct.push(
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    crate::session::level_effect::publish_player_level_effect_in(player, job_world)
                })
            })
            .await,
        );
    }
    direct.append(&mut splash_direct);
    if result.killed || splash_killed {
        direct.push(attr_update(player, world).await);
    }
    // An equipped pet is an owned summon, so its kill credit is committed by
    // this private session event rather than either player attack deadline.
    // Keep the owner's task HUD on the same authoritative transition that was
    // just persisted instead of waiting for an unrelated later command.
    if player.task_state.transition_seq != before.task_state.transition_seq {
        direct.push(task_snapshot(player, world).await);
    }
    publication.publish(world).await;
    for extra in extra_publications {
        extra.publish(world).await;
    }
    Ok(direct)
}

