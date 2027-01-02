use super::*;

pub(super) struct SourceCatchResolution {
    pub(super) publication: Option<CatchPublication>,
    pub(super) messages: Vec<S2cMsg>,
    pub(super) inventory_changed: bool,
    pub(super) skill_changed: bool,
}

impl SourceCatchResolution {
    pub(super) fn rejected(text: &str) -> Self {
        Self {
            publication: None,
            messages: vec![S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: text.to_string(),
            }],
            inventory_changed: false,
            skill_changed: false,
        }
    }
}

/// INTENTIONAL USER-REQUESTED DIVERGENCE (2026-11-15): "remove 捕捉概率".
///
/// The original `TMainForm::CatchPetNpc` (GameServer GameMain.cpp) rejected
/// targets above half HP ("怪物血高于一半时无法捕捉") and then succeeded only
/// when `GmRandom(1, 5 + m_Class * 20) == 1`. By user decision both the HP
/// gate and the random chance are removed: once a target passes every other
/// source rule (capturable pet item, caster level, skill level) the catch
/// always succeeds, even at full HP. Bag-full, cost, and cooldown rules are
/// unchanged.
pub(super) fn source_catch_succeeds_for_eligible_target(_target: &xlqy3_shared::models::NpcInstance) -> bool {
    true
}

pub(super) fn process_source_catch_with_rng_in<R: Rng>(
    target_id: &str,
    skill_index: usize,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    rng: &mut R,
) -> Result<SourceCatchResolution> {
    let Some(map) = world.maps.get(&player.map) else {
        return Ok(SourceCatchResolution::rejected(xlqy3_shared::tr!(
            "当前地图无法捕捉宠物"
        )));
    };
    let Some(index) = map.npcs.iter().position(|npc| {
        npc.id == target_id && npc.entity_kind == EntityKind::Enemy && npc.is_alive()
    }) else {
        return Ok(SourceCatchResolution::rejected(xlqy3_shared::tr!(
            "此动物/怪物无法捕捉"
        )));
    };
    let before = map.npcs[index].clone();
    let Some(definition) = world.data.items.definition(&before.template.name) else {
        return Ok(SourceCatchResolution::rejected(xlqy3_shared::tr!(
            "此动物/怪物无法捕捉"
        )));
    };
    if definition.kind.source_id != 8 {
        return Ok(SourceCatchResolution::rejected(xlqy3_shared::tr!(
            "此动物/怪物无法捕捉"
        )));
    }
    if player.level < before.template.level {
        return Ok(SourceCatchResolution::rejected(xlqy3_shared::tr!(
            "不能捕捉比自己等级高的动物"
        )));
    }
    let learned_level = player.skills[skill_index].level;
    if i32::from(learned_level) < i32::from(before.template.level) / 10 {
        return Ok(SourceCatchResolution::rejected(xlqy3_shared::tr!(
            "技能等级不够无法捕捉此动物"
        )));
    }
    if !source_catch_succeeds_for_eligible_target(&before) {
        // Original failed-roll behavior: the untargeted NPC aggroes the
        // caster. Kept for structure; the override never fails.
        return Ok(SourceCatchResolution {
            publication: Some(CatchPublication::FailureAggro {
                map_id: player.map.clone(),
                target_id: target_id.to_string(),
                player_name: player.name.clone(),
            }),
            messages: Vec::new(),
            inventory_changed: false,
            skill_changed: false,
        });
    }

    let item = world
        .data
        .items
        .new_source_slot_with_rng(&before.template.name, 1, rng)?;
    if crate::inventory::receive_source_item_to_bag(&mut player.inventory, &world.data.items, item)
        .is_err()
    {
        return Ok(SourceCatchResolution::rejected(xlqy3_shared::tr!(
            "背包已满，无法获得捕捉到的宠物"
        )));
    }
    let position = world
        .data
        .passability
        .random_source_npc_position(&player.map, rng)
        .with_context(|| format!("catch could not relocate NPC on '{}'", player.map))?;
    let mut after = before.clone();
    after.x = position.x;
    after.y = position.y;
    after.home_x = position.x;
    after.home_y = position.y;
    after.direction = position.direction;
    after.hp = after.template.life_max;
    after.state = EntityState::Stand;
    after.active_ai = false;

    let skill_before = player.skills[skill_index].clone();
    if i32::from(learned_level) - i32::from(before.template.level) / 10 < 3 {
        crate::crafting::add_live_exp(
            &mut player.skills[skill_index],
            i32::from(learned_level) + 1,
        );
    }
    let map = world
        .maps
        .get_mut(&player.map)
        .expect("catch map disappeared within one turn");
    let removed = map.remove_npc_at(index);
    debug_assert_eq!(removed.id, before.id);
    Ok(SourceCatchResolution {
        publication: Some(CatchPublication::Success {
            map_id: player.map.clone(),
            index,
            before,
            after,
        }),
        messages: Vec::new(),
        inventory_changed: true,
        skill_changed: player.skills[skill_index] != skill_before,
    })
}

/// Show what `prepared` did and carry out its hits.
pub(super) async fn finish_prepared_skill_impact(
    prepared: PreparedSkillImpact,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    publications: &mut Vec<WorldMutationPublication>,
) -> Result<()> {
    let PreparedSkillImpact {
        impact,
        skill_index,
        entry,
        function,
        targets,
        deterministic_catch_seed,
    } = prepared;
    let cast_token = impact.cast_token;
    for npc in &targets.resync_npcs {
        send!(writer, S2cMsg::NpcChanged { npc: npc.clone() });
    }
    if targets.retire_object {
        let (retire_x, retire_y) = targets
            .retire_point
            .unwrap_or((impact.target_x, impact.target_y));
        let presentation =
            retired_skill_presentation(player, &impact, retire_x, retire_y, targets.explode);
        send!(writer, presentation.clone());
        publications.push(WorldMutationPublication::MapEvent(MapEventPublication {
            map_id: impact.map_id.clone(),
            event: presentation,
        }));
    }
    if targets.target_ids.is_empty() {
        return Ok(());
    }
    let mut catch_rng = deterministic_catch_seed.map_or_else(
        rand::rngs::SmallRng::from_entropy,
        rand::rngs::SmallRng::seed_from_u64,
    );
    for target_id in targets.target_ids {
        if function == crate::skills::SourceSkillFunction::Catch {
            let resolution = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    process_source_catch_with_rng_in(
                        &target_id,
                        skill_index,
                        player,
                        job_world,
                        &mut catch_rng,
                    )
                })
            })
            .await?;
            for message in resolution.messages {
                send!(writer, message);
            }
            if resolution.inventory_changed {
                send!(writer, inventory_update(player));
                // Source task item progress is inventory-backed. Catching a
                // live pet therefore changes the visible objective in the
                // same committed command even though it is not a kill drop.
                send!(writer, task_snapshot(player, world).await);
            }
            if resolution.skill_changed {
                send!(
                    writer,
                    S2cMsg::SkillList {
                        skills: player.skills.clone().into_inner(),
                        quick_skill_ids: player.quick_skill_ids.to_vec(),
                    }
                );
            }
            if let Some(publication) = resolution.publication {
                publications.push(WorldMutationPublication::Catch(publication));
            }
            continue;
        }
        let result = if target_id.starts_with("entity/summon/") {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    process_summon_target_attack_in(
                        &target_id,
                        player,
                        job_world,
                        ActionKind::Skill,
                        &entry.name,
                    )
                })
            })
            .await?
        } else {
            process_attack(&target_id, player, world, ActionKind::Skill, &entry.name).await?
        };
        let Some(mut result) = result else {
            continue;
        };
        let moon_box_recheck = if result.killed {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    run_moon_box_kill_recheck_in(player, job_world, &result.npc_name)
                })
            })
            .await?
        } else {
            None
        };
        correlate_skill_action_in_place(
            &mut result.action_result,
            &impact.skill_id,
            impact.client_action_id,
        );
        if let Some(publication) = result.publication.as_mut() {
            publication.correlate_skill_action(&impact.skill_id, impact.client_action_id);
            if let Some(advance) = &moon_box_recheck {
                for message in moon_box_recheck_public_messages(advance) {
                    publication.push_public_event(message);
                }
            }
        }
        send!(writer, result.action_result.clone());
        for event in result.direct_events.drain(..) {
            send!(writer, event);
        }
        if let Some(advance) = &moon_box_recheck {
            let task_data =
                world_job::on_world(world, |job_world| std::sync::Arc::clone(&job_world.data))
                    .await;
            for message in moon_box_recheck_direct_messages(player, &task_data, advance) {
                send!(writer, message);
            }
        }
        if result.killed {
            send!(writer, attr_update(player, world).await);
        }
        if result.killed && result.leveled_up {
            send!(
                writer,
                S2cMsg::LevelUp {
                    level: result.new_level,
                    base_pts: player.base_pts,
                }
            );
            send!(
                writer,
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        crate::session::level_effect::publish_player_level_effect_in(
                            player, job_world,
                        )
                    })
                })
                .await
            );
        }
        if let Some(publication) = result.publication.take() {
            publications.push(publication.into());
        }
        let splash = pet_splash::strike(&result.action_result, player, world, writer).await?;
        publications.extend(splash.into_iter().map(Into::into));
    }
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            finish_source_skill_impact(player, cast_token);
        })
    })
    .await;
    Ok(())
}

pub(super) fn source_skill_level_effect(level: &crate::skills::SkillLevel, key: &str) -> i32 {
    level.effects.get(key).copied().unwrap_or(0)
}

pub(super) fn skill_placement(player: &PlayerState, server_time_ms: u64) -> S2cMsg {
    use xlqy3_shared::models::{MoveAck, MoveAckKind, MovePoint, MoveRejectReason};
    S2cMsg::MoveAck {
        ack: MoveAck {
            acked_client_move_seq: 0,
            server_move_seq: 0,
            server_time_ms,
            map_id: player.map.clone(),
            kind: MoveAckKind::Resync,
            reason: MoveRejectReason::None,
            position: MovePoint { x: player.x, y: player.y },
            direction: player.move_direction,
            speed: u16::from(movement::authoritative_speed(player)),
        },
    }
}

pub(super) fn skill_move_destination(
    player: &PlayerState,
    passability: &passability::PassabilityMap,
    destination: (u16, u16),
    chance: i32,
    roll: i32,
) -> Option<(u16, u16)> {
    let (x, y) = destination;
    if roll >= chance
        || player.x.abs_diff(x) >= 1_280
        || player.y.abs_diff(y) >= 960
        || passability.collision_at(&player.map, x, y) != passability::CollisionClass::Passable
        || !passability.is_open_point(&player.map, x, y, false, 2)
    {
        return None;
    }
    let snap = |v: u16, size: u16| (v - v % size).checked_add(size / 2);
    Some((snap(x, passability::CELL_WIDTH)?, snap(y, passability::CELL_HEIGHT)?))
}

pub(super) fn apply_source_enhance_relocation_with_rng(
    player: &mut PlayerState,
    passability: &passability::PassabilityMap,
    level: &crate::skills::SkillLevel,
    learned_level: u8,
    destination_x: u16,
    destination_y: u16,
    rng: &mut impl Rng,
) -> bool {
    let before = (player.x, player.y);
    let chance = source_skill_level_effect(level, "move");
    let mut destination = before;
    if chance > 0 {
        destination = skill_move_destination(
            player, passability, (destination_x, destination_y), chance, rng.gen_range(1..=100),
        ).unwrap_or(before);
    }
    // Random displacement starts at the successful blink, if any. Publish
    // only the final position and keep the original order of random draws.
    if source_skill_level_effect(level, "random") > 0 {
        destination = passability.random_source_skill_position(
            &player.map, destination.0, destination.1, learned_level, rng,
        ).unwrap_or(destination);
    }
    (player.x, player.y) = destination;
    (player.x, player.y) != before
}

#[cfg(test)]
pub(super) async fn prepare_source_skill_visibility_refresh(
    player: &PlayerState,
    visibility: &SessionVisibility,
    world: &SharedWorld,
    writer: &mut Out,
    publications: &mut Vec<SessionTeleportPublication>,
) -> Result<()> {
    world_job::on_world(world, |job_world| {
        prepare_source_skill_visibility_refresh_in(
            player,
            visibility,
            &mut *job_world,
            writer,
            publications,
        )
    })
    .await
}

/// [`prepare_source_skill_visibility_refresh`] on the world itself (inside a world job).
pub(super) fn prepare_source_skill_visibility_refresh_in(
    player: &PlayerState,
    visibility: &SessionVisibility,
    world: &mut crate::world::World,
    writer: &mut Out,
    publications: &mut Vec<SessionTeleportPublication>,
) -> Result<()> {
    let (view, npcs, items, map_rx) = {
        world.ensure_map_populated(&player.map);
        let map = world
            .maps
            .get(&player.map)
            .ok_or_else(|| anyhow::anyhow!("skill relocation map is not loaded"))?;
        (
            world.client_view(&player.map, player.x, player.y),
            world.visible_entities_at(&player.map, player.x, player.y, &player.name),
            world.visible_floor_items_at(&player.map, player.x, player.y),
            Some(map.subscribe()),
        )
    };
    // A same-map source-skill relocation refreshes the nearby list; it does
    // not re-enter the map. Preserve client-local AutoPickItem deletions in
    // both the wire snapshot and the visibility state published after commit.
    let mut next_visibility = visibility.clone();
    let snapshot = next_visibility.replace_with_items(&player.map, view, &npcs, &items);
    npc_motion::write_projection_in(world, &player.map, writer, snapshot)?;
    publications.push(SessionTeleportPublication {
        map_rx,
        visibility: next_visibility,
    });
    Ok(())
}

pub(super) async fn release_source_skill(
    cast: PendingSkillCast,
    now: Instant,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    publications: &mut Vec<WorldMutationPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
) -> Result<()> {
    let Some(skill_index) = player
        .skills
        .iter()
        .position(|entry| entry.skill_id == cast.skill_id)
    else {
        return Ok(());
    };
    let entry = player.skills[skill_index].clone();
    let Some((template, level)) = ({
        // A world job (stage 3a-5, `session::world_job`).
        let job_result = world_job::on_world(world, |job_world| {
            let world = &mut *job_world;
            {
                world
                    .data
                    .skills
                    .get_by_id(&cast.skill_id)
                    .cloned()
                    .and_then(|template| {
                        crate::skills::runtime_level_for_entry(&template, &entry)
                            .map(|level| (template, level))
                    })
            }
        })
        .await;
        job_result
    }) else {
        return Ok(());
    };
    if player.dead
        || player.map != cast.map_id
        || player.entity_state != EntityState::Magic
        || entry.level != cast.learned_level
    {
        if player.entity_state == EntityState::Magic {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    movement::stand(player, player.move_direction);
                })
            })
            .await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    player.entity_state = EntityState::Stand;
                })
            })
            .await;
        }
        return Ok(());
    }
    let Some(function) = crate::skills::source_skill_function(&template) else {
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                movement::stand(player, player.move_direction);
            })
        })
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                player.entity_state = EntityState::Stand;
            })
        })
        .await;
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::Skill,
                &cast.target_id,
                &entry.name,
                "unsupported-skill-function",
            )
        );
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
        return Ok(());
    };
    if let Some(reason) = function.active_cast_rejection() {
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                movement::stand(player, player.move_direction);
            })
        })
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                player.entity_state = EntityState::Stand;
            })
        })
        .await;
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::Skill,
                &cast.target_id,
                &entry.name,
                reason,
            )
        );
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
        return Ok(());
    }
    if !crate::inventory::has_skill_cast_item(player, &level.req_item) {
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                movement::stand(player, player.move_direction);
            })
        })
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                player.entity_state = EntityState::Stand;
            })
        })
        .await;
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::Skill,
                &cast.target_id,
                &entry.name,
                "cast-item-missing-at-release",
            )
        );
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
        return Ok(());
    }

    let consumed_item = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| -> Result<_> {
            Ok(
                crate::inventory::consume_skill_cast_item(player, &level.req_item)
                    .map_err(|error| anyhow::anyhow!(error.0))?,
            )
        })
    })
    .await?;
    let maxima = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            let stats = crate::effects::effective_player_stats(player, &world.data.skills);
            [
                stats.life_max,
                stats.thew_max,
                stats.mana_max,
                stats.dander_max,
            ]
        })
    })
    .await;
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            crate::skills::consume_source_cast_resources_with_maxima(player, &level, maxima);
        })
    })
    .await;
    // Source GameMain.cpp:1914 zeroes m_Timer for 下个技能无冷却, but the same
    // cast then sets it back to m_Interval (1923 / 11869): no effect.
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            let cooldown = player.perks.cooldown(level.timing.cooldown);
            player.skills[skill_index].cooldown_ticks = cooldown;
        })
    })
    .await;
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            player.pending_item_use = None;
        })
    })
    .await;
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            movement::stand(player, player.move_direction);
        })
    })
    .await;
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            skill_release::begin(player, now);
        })
    })
    .await;
    // `法术有效时间` opens when the magic is released (GameMain.cpp:1925,
    // 11871); later object reports are refused once it has elapsed.
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            player.source_magic_window_secs = SOURCE_MAGIC_WINDOW_SECS;
        })
    })
    .await;

    for presentation in released_skill_presentations(player, &cast, template.move_code) {
        send!(writer, presentation.clone());
        publications.push(WorldMutationPublication::MapEvent(MapEventPublication {
            map_id: cast.map_id.clone(),
            event: presentation,
        }));
    }

    // `RecvSpcMagic`「防止PK无敌作弊」(GameMain.cpp:1968-1972): ATTACK and
    // LOWER casts queue `SpcPkMpc` hurts on players the gate allows.
    if matches!(
        function,
        crate::skills::SourceSkillFunction::Attack | crate::skills::SourceSkillFunction::Lower
    ) {
        publications.push(WorldMutationPublication::PvpSkill(
            crate::world::pvp_skill::PvpSkillCast {
                caster_name: player.name.clone(),
                map_id: cast.map_id.clone(),
                skill_id: template.id.clone(),
                caster_x: cast.actor_x,
                caster_y: cast.actor_y,
                dest_x: cast.target_x,
                dest_y: cast.target_y,
                target_player: cast
                    .target_id
                    .strip_prefix("entity/player/")
                    .unwrap_or_default()
                    .to_string(),
            },
        ));
    }
    if function.is_offensive() && template.damage_cap > 0 {
        let schedule = crate::skills::source_impact_schedule(
            template.move_code,
            cast.learned_level,
            &level,
            &template.anim_timing,
            cast.actor_x,
            cast.actor_y,
            cast.target_x,
            cast.target_y,
        );
        if !schedule.is_empty() {
            let cast_token = cast.geometry_seed;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    player
                        .pending_skill_impact_budgets
                        .push(PendingSkillImpactBudget {
                            cast_token,
                            remaining_impacts: u16::try_from(schedule.len()).unwrap_or(u16::MAX),
                            retired_objects: HashSet::new(),
                        });
                })
            })
            .await;
            let (mut at_once, mut waiting) = (Vec::new(), Vec::new());
            for scheduled in schedule {
                let impact = PendingSkillImpact {
                    cast_token,
                    skill_id: cast.skill_id.clone(),
                    client_action_id: cast.client_action_id,
                    learned_level: cast.learned_level,
                    target_type: cast.target_type,
                    target_id: cast.target_id.clone(),
                    target_x: cast.target_x,
                    target_y: cast.target_y,
                    map_id: cast.map_id.clone(),
                    actor_x: cast.actor_x,
                    actor_y: cast.actor_y,
                    direction: cast.direction,
                    geometry_seed: cast.geometry_seed,
                    geometry_phase: scheduled.geometry_phase,
                    geometry_step: scheduled.geometry_step,
                    projectile_begin: scheduled.projectile_begin,
                    projectile_end: scheduled.projectile_end,
                    timer_carry: scheduled.timer_carry,
                    completes_object: scheduled.completes_object,
                    impact_at: now + scheduled.delay,
                };
                if scheduled.delay.is_zero() {
                    queue_source_skill_impacts(&mut waiting, player, world).await;
                    at_once.push(impact);
                } else {
                    let at_once = std::mem::take(&mut at_once);
                    apply_source_skill_impacts(at_once, player, world, writer, publications)
                        .await?;
                    waiting.push(impact);
                }
            }
            apply_source_skill_impacts(at_once, player, world, writer, publications).await?;
            queue_source_skill_impacts(&mut waiting, player, world).await;
        }
    } else if function == crate::skills::SourceSkillFunction::Summon {
        let intent = crate::summons::resolve_player_skill_intent(
            &player.name,
            player.level,
            &cast.map_id,
            cast.actor_x,
            cast.actor_y,
            cast.direction,
            &template,
            &level,
            cast.learned_level,
        )?;
        publications.push(WorldMutationPublication::SummonReplace(intent));
    } else if !cast.target_id.is_empty()
        && matches!(
            function,
            crate::skills::SourceSkillFunction::Enhance
                | crate::skills::SourceSkillFunction::Recover
                | crate::skills::SourceSkillFunction::Relive
                | crate::skills::SourceSkillFunction::Turn
        )
    {
        let target_player = cast
            .target_id
            .strip_prefix("entity/player/")
            .filter(|name| !name.is_empty())
            .ok_or_else(|| anyhow::anyhow!("validated player skill target lost its identity"))?;
        // `SetSpcStateEffect` sets the caster-owned KsSkill active even when
        // IsBeMagic redirects the shared effect slots to another player.
        if function == crate::skills::SourceSkillFunction::Enhance {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    crate::effects::activate_owned_skill(
                        &mut player.effects,
                        &template.id,
                        i32::from(level.timing.duration),
                    );
                })
            })
            .await;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    crate::effects::age_owned_skill_from_cast_start(
                        &mut player.effects,
                        &template.id,
                        i32::from(level.timing.duration),
                        i32::from(level.timing.cast_delay),
                    );
                })
            })
            .await;
        }
        publications.push(WorldMutationPublication::PlayerSkillEffect(
            crate::world::PlayerSkillEffect {
                target_player: target_player.to_string(),
                caster_name: player.name.clone(),
                map_id: cast.map_id.clone(),
                skill_id: template.id.clone(),
                learned_level: cast.learned_level,
            },
        ));
    } else if cast.target_id.is_empty()
        && (matches!(
            function,
            crate::skills::SourceSkillFunction::Enhance
                | crate::skills::SourceSkillFunction::Recover
                | crate::skills::SourceSkillFunction::Rebound
                | crate::skills::SourceSkillFunction::Immunity
                | crate::skills::SourceSkillFunction::Turn
                | crate::skills::SourceSkillFunction::Append
        ) || (function == crate::skills::SourceSkillFunction::Lower
            && template.damage_cap == 0
            && template.target == "SELF_OR_CASTER_AREA"))
    {
        let sacrifices_summon = level
            .effects
            .get("summon_life")
            .is_some_and(|value| *value > 0);
        if sacrifices_summon {
            if let Some(publication) = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    reserve_owned_summon_sacrifice_in(player, job_world)
                })
            })
            .await
            {
                let maximum = world_job::run(world, player, |world, job_player| {
                    world_job::with_player(world, job_player, |world, player| {
                        crate::effects::effective_player_stats(player, &world.data.skills).life_max
                    })
                })
                .await;
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        player.life = crate::effects::source_add_resource(
                            player.life,
                            level.stat_bonus.bonus_life,
                            maximum,
                        );
                    })
                })
                .await;
                publications.push(WorldMutationPublication::SummonSacrifice(publication));
            }
        }
        let relocated = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |world, player| {
                let relocated = if function == crate::skills::SourceSkillFunction::Enhance {
                    let mut rng = rand::rngs::SmallRng::from_entropy();
                    apply_source_enhance_relocation_with_rng(
                        player,
                        &world.data.passability,
                        &level,
                        cast.learned_level,
                        cast.target_x,
                        cast.target_y,
                        &mut rng,
                    )
                } else {
                    false
                };
                crate::effects::apply_player_skill(player, &world.data.skills, &template, &level);
                crate::effects::age_owned_skill_from_cast_start(
                    &mut player.effects,
                    &template.id,
                    i32::from(level.timing.duration),
                    i32::from(level.timing.cast_delay),
                );
                relocated
            })
        })
        .await;
        if relocated {
            // A successful checkpoint only advances the prediction leash.
            // A skill displacement must replace the owner's predicted position.
            let (moved, relocated_player) =
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |world, player| {
                        player.effects.values[crate::effects::VALUE_MOVE] = 1;
                        let moved = skill_placement(player, world.simulation_clock.unix_time_ms());
                        player.effects.values[crate::effects::VALUE_MOVE] = 0;
                        (moved, player.clone())
                    })
                })
                .await;
            send!(writer, moved);
            publications.push(WorldMutationPublication::SkillRelocation(
                SkillRelocationPublication {
                    player: relocated_player,
                },
            ));
        }
    }

    send!(writer, state_update(player, world).await);
    send!(
        writer,
        S2cMsg::SkillList {
            skills: player.skills.clone().into_inner(),
            quick_skill_ids: player.quick_skill_ids.to_vec(),
        }
    );
    if consumed_item.is_some() {
        send!(writer, inventory_update(player));
    }
    player_state_publications.push(PlayerStatePublication {
        player: player.clone(),
    });
    Ok(())
}

