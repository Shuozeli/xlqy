use super::*;

/// Apply one world-tick NPC hit through the owning authenticated session.
///
/// This is intentionally separate from the public map broadcast path: the
/// player and owned-pet map state commit together in memory, then the player
/// snapshot is mirrored without blocking the world tick.
pub(super) fn advance_owned_pet_hit_in(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    _storage_url: &str,
    hit: crate::world::NpcAggroHit,
) -> Result<Vec<S2cMsg>> {
    if hit.target_entity_id != format!("entity/pet/{}", player.name)
        || hit.target_player != player.name
        || hit.map_id != player.map
    {
        return Ok(Vec::new());
    }

    let before = player.clone();
    let mut rng = rand::rngs::SmallRng::from_entropy();
    let skills = world.data.skills.clone();
    let Some(plan) = world
        .maps
        .get(&hit.map_id)
        .and_then(|map| map.prepare_owned_pet_hit(&hit, &skills, &mut rng))
    else {
        return Ok(Vec::new());
    };
    let valid_equipped_pet = player.inventory.equip[9].as_ref().is_some_and(|item| {
        item.kind == 8
            && item.pet_life > 0
            && item.pet_life == plan.target_life_before()
            && world.data.items.definition(&item.name).is_some()
    });
    if !valid_equipped_pet {
        return Ok(Vec::new());
    }
    player.inventory.equip[9]
        .as_mut()
        .expect("validated equipped pet")
        .pet_life = plan.target_life_after();
    let pet_died = plan.target_life_after() == 0;
    let death = if pet_died {
        // PetBeAttackByNpc: death costs one faith; a carried 宠物自动复活卷轴
        // waives the loss and brings the pet back at full life instead.
        crate::pets::services::apply_pet_death(
            player,
            &world.data.items,
            crate::inventory::source_local_day(),
        )
    } else {
        crate::pets::services::PetDeathOutcome::default()
    };

    let committed = world
        .maps
        .get_mut(&hit.map_id)
        .is_some_and(|map| map.commit_owned_pet_hit(plan));
    if !committed {
        *player = before;
        anyhow::bail!("owned-pet hit could not commit to authoritative map");
    }
    let mut messages = Vec::new();
    if death.revived {
        // The killing blow was published; the corpse is replaced on the spot
        // by the revived pet at full life (despawn + spawn, like a map NPC
        // relive), so every client shows it without any player action.
        world.sync_owned_pet(player);
        messages.push(xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!(
            "宠物已经复活"
        )));
    } else if pet_died {
        // Clear any passive bonuses contributed by the now-dead mythic pet.
        crate::equipment::recalculate_player(
            player,
            &world.data.items,
            crate::inventory::source_local_day(),
        );
        crate::effects::clamp_player_resources(player, &world.data.skills);
        messages.push(attr_update_with(player, &world.data));
        messages.push(state_update_with(player, &world.data));
    }
    world.snapshot_player_nonblocking(account, revision, player);
    if world.online.contains_key(&player.name) {
        world.online.insert(player.name.clone(), player.clone());
    }
    messages.insert(0, inventory_update(player));
    Ok(messages)
}

pub(crate) async fn advance_npc_hit(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    hit: crate::world::NpcAggroHit,
) -> Result<Vec<S2cMsg>> {
    let mut npc_hit_armour_wear = crate::equipment::WeaponWearOutcome::default();
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    if hit.target_kind == xlqy3_shared::models::NpcTargetKind::Pet {
        return world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                advance_owned_pet_hit_in(account, revision, player, job_world, _storage_url, hit)
            })
        })
        .await;
    }
    if hit.target_kind != xlqy3_shared::models::NpcTargetKind::Player
        || hit.target_entity_id != crate::world::player_entity_id(&player.name)
        || hit.target_player != player.name
        || hit.map_id != player.map
        || player.dead
        || player.life <= 0
        || player.effects.timers[crate::effects::TIMER_HIDE] > 0
        || crate::source_flags::active(player, crate::source_flags::HIDE)
    {
        return Ok(Vec::new());
    }

    let before = player.clone();
    let mut rng = rand::rngs::SmallRng::from_entropy();
    let (npc_x, npc_y, resolved, applied, reaction, player_stats) = {
        // A world job (stage 3a, `session::world_job`).
        let job_result = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(
                job_world,
                job_player,
                |job_world, player| -> std::ops::ControlFlow<_, _> {
                    let world = &mut *job_world;
                    let Some(npc) = world
                        .maps
                        .get(&hit.map_id)
                        .and_then(|map| map.find_npc(&hit.npc_id))
                        .filter(|npc| npc.is_alive())
                        .cloned()
                    else {
                        return std::ops::ControlFlow::Break(Ok(Vec::new()));
                    };
                    if let Some(map) = world.maps.get_mut(&hit.map_id) {
                        map.companions_notice(&player.name, &hit.npc_id);
                    }
                    let resolved = resolve_npc_player_hit(
                        &npc,
                        player,
                        &world.data.skills,
                        hit.attack_kind,
                        &hit.ability,
                        &mut rng,
                    );
                    let impact_x = match hit.attack_kind {
                        NpcAttackKind::Physical => 64,
                        NpcAttackKind::Magic => resolved.impact_range,
                    }
                    .clamp(0, i32::from(u16::MAX)) as u16;
                    let impact_y = match hit.attack_kind {
                        NpcAttackKind::Physical => 32,
                        NpcAttackKind::Magic => resolved.impact_range / 2,
                    }
                    .clamp(0, i32::from(u16::MAX)) as u16;
                    if player.x.abs_diff(hit.target_origin_x) > impact_x
                        || player.y.abs_diff(hit.target_origin_y) > impact_y
                    {
                        return std::ops::ControlFlow::Break(Ok(Vec::new()));
                    }

                    if hit.attack_kind == NpcAttackKind::Physical {
                        control_timers::release_faint_on_physical_hit(player);
                    }
                    if let Some((template, level)) = &resolved.skill {
                        crate::effects::apply_npc_skill_to_player(
                            player,
                            &world.data.skills,
                            template,
                            level,
                            npc.template.magic_level,
                        );
                    }
                    player.effects.values[crate::effects::VALUE_SUCK] =
                        resolved.hit.shield_remaining.max(0);
                    let player_stats =
                        crate::effects::effective_player_stats(player, &world.data.skills);
                    let applied = if resolved.hit.is_miss {
                        crate::effects::AppliedPlayerDamage::default()
                    } else {
                        crate::effects::apply_damage_to_player_with_maxima(
                            player,
                            resolved.hit.damage,
                            player_stats.life_max,
                            player_stats.dander_max,
                        )
                    };
                    // Source SpcBeAttackByNpc: SubEquipWear(Spc, Life) on the clamped
                    // hit (GameMain.cpp:4909), before the dander gain.
                    if !resolved.hit.is_miss {
                        npc_hit_armour_wear = crate::combat::apply_source_armour_wear(
                            player,
                            &world.data.items,
                            applied.requested,
                            false,
                        );
                    }
                    // The source applies physical-hit life/mana recovery after damage and
                    // sends rebound damage through NpcBeAttackBySpc.
                    let reaction = crate::effects::apply_on_hit_reaction(
                        player,
                        &world.data.skills,
                        applied.requested,
                        hit.attack_kind == NpcAttackKind::Magic,
                    );
                    std::ops::ControlFlow::Continue((
                        npc.x,
                        npc.y,
                        resolved,
                        applied,
                        reaction,
                        player_stats,
                    ))
                },
            )
        })
        .await;
        match job_result {
            std::ops::ControlFlow::Continue(value) => value,
            std::ops::ControlFlow::Break(early) => return early,
        }
    };

    let rebound_result = match crate::combat::process_reflected_npc_damage(
        &hit.npc_id,
        player,
        world,
        reaction.reflected_damage,
    )
    .await
    {
        Ok(result) => result,
        Err(error) => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    restore_authenticated_player_in(player, &before, job_world)
                })
            })
            .await;
            return Err(error);
        }
    };

    let (died, saved_note) = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            if applied.killed {
                let life_max =
                    crate::effects::effective_player_stats(player, &job_world.data.skills).life_max;
                crate::death::finish_monster_hit(player, life_max)
            } else {
                (false, None)
            }
        })
    })
    .await;
    let knocked_off_mount = !died
        && world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                knock_off_mount_after_hit_in(player, before.life, job_world, &mut rng)
            })
        })
        .await;
    if died {
        let killer = xlqy3_shared::player_log::KILLER_MONSTER;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                crate::player_log::killed_by(player, &hit.npc_name, killer);
            })
        })
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                clear_basic_attack(player);
            })
        })
        .await;
        // A world job (stage 3a, `session::world_job`).
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                let world = &mut *job_world;
                crate::equipment::recalculate_player(
                    player,
                    &world.data.items,
                    crate::inventory::source_local_day(),
                );
                crate::effects::clamp_player_resources(player, &world.data.skills);
                world.data.mounts.synchronize_player(player);
            })
        })
        .await;
    }

    let death_dialogue_start = if died {
        match world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                begin_source_player_death_dialogue_in(player, job_world)
            })
        })
        .await
        {
            Ok(started) => Some(started),
            Err(error) => {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        restore_authenticated_player_in(player, &before, job_world)
                    })
                })
                .await;
                return Err(error).context("selected source player-death dialogue failed");
            }
        }
    } else {
        None
    };
    let death_task_messages = if let Some((_, advance)) = death_dialogue_start.as_ref() {
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                task_mutation_messages_in(player, job_world, &advance.effects)
            })
        })
        .await
    } else {
        Vec::new()
    };

    world
        .lease()
        .await
        .snapshot_player_nonblocking(account, revision, player);
    let death_dialogue = if let Some((mut publication, advance)) = death_dialogue_start {
        publication.synchronize_durable_variables(player);
        publication.publish(world).await;
        Some(advance)
    } else {
        None
    };

    let target_id = crate::world::player_entity_id(&player.name);
    let direction = movement::source_direction_from_vector(
        i32::from(player.x) - i32::from(npc_x),
        i32::from(player.y) - i32::from(npc_y),
    );
    let attack = S2cMsg::ActionResult {
        kind: match hit.attack_kind {
            NpcAttackKind::Physical => ActionKind::BasicAttack,
            NpcAttackKind::Magic => ActionKind::Skill,
        },
        result: if resolved.hit.is_miss {
            ActionResultKind::Miss
        } else if died {
            ActionResultKind::Killed
        } else {
            ActionResultKind::Hit
        },
        actor_id: hit.npc_id.clone(),
        target_id: target_id.clone(),
        ability: hit.ability,
        actor_x: npc_x,
        actor_y: npc_y,
        target_x: player.x,
        target_y: player.y,
        direction,
        damage: if resolved.hit.is_miss {
            0
        } else {
            applied.requested
        },
        target_life: player.life,
        target_life_max: player_stats.life_max,
        critical: resolved.hit.is_crit && !resolved.hit.is_miss,
        item_name: String::new(),
        quantity: 0,
        map_id: player.map.clone(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    };
    let legacy_hit = S2cMsg::PlayerHit {
        target: player.name.clone(),
        attacker: hit.npc_name,
        damage: if resolved.hit.is_miss {
            0
        } else {
            applied.requested
        },
        element: resolved.hit.element,
        is_crit: resolved.hit.is_crit,
        is_miss: resolved.hit.is_miss,
    };
    let death = died.then(|| S2cMsg::ActionResult {
        kind: ActionKind::Death,
        result: ActionResultKind::Killed,
        actor_id: target_id,
        target_id: hit.npc_id,
        ability: String::new(),
        actor_x: player.x,
        actor_y: player.y,
        target_x: npc_x,
        target_y: npc_y,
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

    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            if died {
                world.clear_owned_summon_target_on_owner_death(&player.name, &player.map);
                world.remove_player_contributions_on_death(&player.name, &player.map);
            }
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            let team_update = world.sync_party_player_projection(player);
            if let Some(map) = world.maps.get(&player.map) {
                map.broadcast(attack.clone());
                map.broadcast(legacy_hit.clone());
                if let Some(death) = &death {
                    map.broadcast(death.clone());
                }
                map.broadcast(S2cMsg::NpcChanged {
                    npc: crate::world::player_view(player, &world.data),
                });
            }
            if let Some(team_update) = team_update {
                publish_private_team_message(&world, "", &team_update);
            }
        })
    })
    .await;

    let mut direct = vec![attack, legacy_hit];
    if let Some(death) = death {
        direct.push(death);
    }
    if let Some(text) = saved_note {
        direct.push(S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text,
        });
    }
    if knocked_off_mount {
        world_job::on_world(world, |job_world| {
            direct.push(mount_appearance(player, &job_world.data));
        })
        .await;
    }
    direct.push(state_update(player, world).await);
    if npc_hit_armour_wear.durability_changed && !died {
        direct.push(inventory_update(player));
    }
    if died {
        direct.push(attr_update(player, world).await);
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
                direct.push(task_snapshot(player, world).await);
            }
        }
    }
    if let Some(mut rebound) = rebound_result {
        direct.append(&mut rebound.direct_events);
        if rebound.killed && rebound.leveled_up {
            direct.push(S2cMsg::LevelUp {
                level: rebound.new_level,
                base_pts: player.base_pts,
            });
            direct.push(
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
        if let Some(publication) = rebound.publication.take() {
            publication.publish(world).await;
        }
    }
    Ok(direct)
}

pub(crate) const SOURCE_PLAYER_DEATH_SCRIPT_ID: &str = "talk\\主角\\主角死亡.txt";
pub(super) const SOURCE_PLAYER_DEATH_SCRIPT_SHA256: &str =
    "aa1bb72eb6a351d813b2f57e1b3e74f469b73e85b7de28c3c396de0efdb6095a";

/// Start the selected client's exact death -> revive-check -> revive-menu
/// script chain. `GameMain.cpp::SpcDie` invokes this client script after the
/// authoritative death transition; keeping it here makes every transport use
/// the same session-bound dialogue capability.
#[cfg(test)]
pub(super) async fn begin_source_player_death_dialogue(
    player: &mut PlayerState,
    world: &SharedWorld,
) -> Result<(TaskDialoguePublication, crate::task_ir::DialogueAdvance)> {
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            begin_source_player_death_dialogue_in(player, job_world)
        })
    })
    .await
}

/// [`begin_source_player_death_dialogue`] on the world itself (inside a world job).
pub(super) fn begin_source_player_death_dialogue_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
) -> Result<(TaskDialoguePublication, crate::task_ir::DialogueAdvance)> {
    anyhow::ensure!(player.dead && player.life == 0, "player is not dead");
    let checkpoint = player.clone();
    let result = (|| -> Result<_> {
        let script = world
            .data
            .task_ir
            .as_ref()
            .and_then(|catalogue| catalogue.script(SOURCE_PLAYER_DEATH_SCRIPT_ID))
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("selected source player-death script is unavailable"))?;
        anyhow::ensure!(
            script.id == SOURCE_PLAYER_DEATH_SCRIPT_ID
                && script.runtime == "client"
                && script.virtual_path == "\\Talk\\主角\\主角死亡.txt"
                && script.entry_procedure == "Main"
                && script.source_vm_parse_status == "source-vm-parseable"
                && script.source_vm_first_invalid_line.is_none()
                && script.source.sha256 == SOURCE_PLAYER_DEATH_SCRIPT_SHA256
                && script.source.bytes == 58
                && !script.source.decode_replacement,
            "selected source player-death script metadata drifted"
        );

        let previous = world.task_dialogues.get(&player.name).cloned();
        let mut dialogue = crate::task_ir::TaskDialogueSession::new_detached_script(
            &script,
            "player-death/revive".into(),
            player,
        )?;
        dialogue.apply_source_unix_ms(world.simulation_clock.unix_time_ms());
        if let Some(client_variables) = world.client_script_variables.get(&player.name).cloned() {
            dialogue.apply_connection_client_variables(&client_variables);
        }
        if let Some(active) = world.owners.linked.get(&player.name) {
            dialogue.apply_connection_screen_fade(&active.screen_fade);
            dialogue.apply_connection_compact_selection(active.dialogue_selection);
        }
        let online_players = world.source_connection_snapshot();
        let crate::world::World {
            data: game_data,
            maps,
            source_drops,
            source_death_scripts,
            ..
        } = &mut *world;
        let crate::world::GameData {
            task_ir,
            task_objectives,
            items,
            crafting,
            skills,
            source_portals,
            passability,
            source_flowers,
            ..
        } = &**game_data;
        let advance = dialogue.start_with_authoritative_world_runtime(
            player,
            task_objectives,
            items,
            crafting,
            skills,
            task_ir
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?,
            &online_players,
            maps,
            source_portals,
            passability,
            source_drops,
            source_flowers,
            source_death_scripts,
        )?;
        anyhow::ensure!(
            !advance.complete && !advance.effects.travel_changed,
            "selected source player-death script did not yield its revive menu"
        );
        anyhow::ensure!(
            advance.world_actions.is_empty() && advance.database_actions.is_empty(),
            "selected source player-death menu crossed its dialogue boundary"
        );
        anyhow::ensure!(
            matches!(
                advance.message.as_ref(),
                Some(S2cMsg::DialogueNode {
                    kind: xlqy3_shared::models::DialogueNodeKind::Choice,
                    choices,
                    ..
                }) if choices.iter().map(|choice| choice.label.as_str()).eq([
                    xlqy3_shared::tr!("1.回城复活"),
                    xlqy3_shared::tr!("2.还魂丹原地复活"),
                    xlqy3_shared::tr!("3.花费仙币原地复活"),
                ])
            ),
            "selected source player-death script yielded the wrong revive menu"
        );
        let publication = TaskDialoguePublication {
            player_name: player.name.clone(),
            before: previous,
            client_variables: dialogue.connection_client_variables().clone(),
            screen_fade: dialogue.connection_screen_fade().clone(),
            compact_selection: dialogue.connection_compact_selection(),
            after: Some(dialogue),
        };
        Ok((publication, advance))
    })();
    if result.is_err() {
        *player = checkpoint;
    }
    result
}

/// Resolve the lifecycle-only part of dialogue target validation. Detached
/// source scripts (login, item and player-death flows) have no NPC target and
/// remain valid while the character is dead. Entity-owned conversations still
/// require a living player before the world can validate range and identity.
pub(super) fn prevalidate_dialogue_response_target(
    player_dead: bool,
    requires_entity_target: bool,
) -> Option<bool> {
    if !requires_entity_target {
        Some(true)
    } else if player_dead {
        Some(false)
    } else {
        None
    }
}

/// `Assistant.cpp::MainLoop` only returns while the player is dead; it leaves
/// `m_Running` set. The detached source revive menu therefore is not a manual
/// assistant takeover even though ordinary NPC dialogue choices are.
pub(super) fn preserves_assistant_for_dead_detached_dialogue(
    player_dead: bool,
    requires_entity_target: Option<bool>,
    message: &C2sMsg,
) -> bool {
    player_dead
        && requires_entity_target == Some(false)
        && matches!(message, C2sMsg::DialogueResponse { .. })
}

