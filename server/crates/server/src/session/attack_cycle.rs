use super::*;

/// The source client activates every 40 ms. With the default attack interval
/// zero, `NextFrame` advances every second activation (80 ms), submits the hit
/// at frame 7 of 10, completes at frame 10, then waits 15 activations.
pub(crate) const BASIC_ATTACK_WIND_UP: Duration = Duration::from_millis(560);
pub(crate) const BASIC_ATTACK_ANIMATION: Duration = Duration::from_millis(800);
pub(crate) const BASIC_ATTACK_RECOVERY: Duration = Duration::from_millis(600);
use crate::player_targets::BASIC_ATTACK_IDLE;
pub(super) const BASIC_ATTACK_WINDING_UP: u8 = 1;
pub(super) const BASIC_ATTACK_RECOVERING: u8 = 2;


#[cfg(test)]
pub(super) async fn begin_basic_attack_cycle(
    target_id: &str,
    repeated: bool,
    now: Instant,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<bool> {
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            let writer = &mut job_out;
            if repeated {
                return repeat_swing::begin(job_world, player, target_id, now, writer);
            }
            let from = SwingFrom::Anywhere;
            begin_basic_attack_cycle_in(target_id, from, now, player, job_world, writer)
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

/// [`begin_basic_attack_cycle`] on the world itself (inside a world job).
pub(super) fn begin_basic_attack_cycle_in(
    target_id: &str,
    from: SwingFrom,
    now: Instant,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
) -> Result<bool> {
    begin_attack_cycle_in(target_id, from, None, now, player, world, writer)
}

/// Source action index `NPC_ATTACK`: the plain swing a transformed player's
/// forced attack uses (GameClient GameMain.cpp:740-741).
pub(super) const SOURCE_NPC_ATTACK_ACTION: u8 = 6;

/// How often an attack held through a stun checks whether it can swing: a
/// few source AI ticks (25 per second), so the swing follows the stun's end.
pub(super) const STUNNED_ATTACK_RETRY: Duration = Duration::from_millis(200);

/// Keep `target_id` as the attack object while the player cannot swing. The
/// recovery deadline brings the attack back through the normal repeat, which
/// swings once the stun is over or ends the attack if the target is gone.
pub(super) fn hold_basic_attack_through_stun(target_id: &str, now: Instant, player: &mut PlayerState) {
    clear_basic_attack(player);
    player.basic_attack_target = target_id.to_string();
    player.basic_attack_phase = BASIC_ATTACK_RECOVERING;
    player.basic_attack_deadline = Some(now + STUNNED_ATTACK_RETRY);
}

/// Ctrl+left click on the ground (强制攻击, GameClient GameMain.cpp:736-744):
/// `KmNpc::DoAttack` swings toward the snapped cell with no object
/// (blade2/src/KmNpc.cpp:319-370). The server picks whatever that swing
/// would hit ([`crate::world::World::forced_attack_victim`]; players only
/// through `combat::can_damage`) and runs one swing, never an auto-repeat.
#[cfg(test)]
pub(super) async fn begin_forced_attack(
    x: u16,
    y: u16,
    now: Instant,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<bool> {
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            let writer = &mut job_out;
            begin_forced_attack_in(x, y, now, player, job_world, writer)
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

/// [`begin_forced_attack`] on the world itself (inside a world job).
pub(super) fn begin_forced_attack_in(
    x: u16,
    y: u16,
    now: Instant,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
) -> Result<bool> {
    let direction = movement::source_direction_from_vector(
        i32::from(x) - i32::from(player.x),
        i32::from(y) - i32::from(player.y),
    );
    let victim = world
        .forced_attack_victim(player, direction)
        .unwrap_or_default();
    let from = SwingFrom::Anywhere;
    begin_attack_cycle_in(&victim, from, Some((x, y)), now, player, world, writer)
}

pub(super) fn begin_attack_cycle_in(
    target_id: &str,
    from: SwingFrom,
    forced_point: Option<(u16, u16)>,
    now: Instant,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
) -> Result<bool> {
    if player.is_mounted() {
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::BasicAttack,
                target_id,
                xlqy3_shared::tr!("普通攻击"),
                "mounted",
            )
        );
        send!(
            writer,
            xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!("坐骑状态不能攻击"))
        );
        return Ok(false);
    }
    if player.dead {
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::BasicAttack,
                target_id,
                xlqy3_shared::tr!("普通攻击"),
                "invalid-state",
            )
        );
        return Ok(false);
    }
    if matches!(player.entity_state, EntityState::Sit | EntityState::Magic) {
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::BasicAttack,
                target_id,
                xlqy3_shared::tr!("普通攻击"),
                "invalid-state",
            )
        );
        return Ok(false);
    }
    // `KmNpc::DoAttack`: no swing while stunned or immune (applies to both
    // targeted basic attacks and forced-point swings).
    if player.effects.timers[crate::effects::TIMER_FAINT] > 0
        || player.effects.timers[crate::effects::TIMER_IMMUNITY] > 0
    {
        // DoAttack only returns: the player AI keeps `m_Object` and calls
        // `DoWithObject` again every AI tick, so the swing comes once the
        // stun ends (blade2/src/KmNpc.cpp:319-333, 1049-1086). A forced
        // swing has no object (`m_Object = NULL`) and is simply lost.
        if forced_point.is_none() && !target_id.is_empty() {
            hold_basic_attack_through_stun(target_id, now, player);
            return Ok(false);
        }
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::BasicAttack,
                target_id,
                xlqy3_shared::tr!("普通攻击"),
                "invalid-state",
            )
        );
        return Ok(false);
    }
    if player.basic_attack_phase != BASIC_ATTACK_IDLE {
        let reason = if player.basic_attack_phase == BASIC_ATTACK_WINDING_UP {
            "attack-windup"
        } else {
            "attack-recovery"
        };
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::BasicAttack,
                target_id,
                xlqy3_shared::tr!("普通攻击"),
                reason,
            )
        );
        return Ok(false);
    }

    let target = if let (Some(point), true) = (forced_point, target_id.is_empty()) {
        Ok(point)
    } else {
        match world.validate_basic_attack_target(&player.map, player.x, player.y, target_id) {
            Ok(target) => {
                if from == SwingFrom::Nearer {
                    Err(EntityTargetError::OutOfRange)
                } else {
                    Ok((target.x, target.y))
                }
            }
            Err(npc_error) => {
                match world.validate_basic_player_target(&player.map, player.x, player.y, target_id)
                {
                    Ok(target) => {
                        let pk_mode = world.maps.get(&player.map).map_or(1, |map| map.pk_mode);
                        let same_party = world.players_share_party(&player.name, &target.name);
                        if crate::social::can_pk(
                            target,
                            player,
                            pk_mode,
                            &world.data.pk_rules,
                            same_party,
                        ) && from != SwingFrom::Nearer
                        {
                            Ok((target.x, target.y))
                        } else {
                            Err(EntityTargetError::InvalidState)
                        }
                    }
                    Err(_) => world
                        .validate_basic_summon_target(player, target_id)
                        .and_then(|target| {
                            if from == SwingFrom::Nearer {
                                Err(EntityTargetError::OutOfRange)
                            } else {
                                Ok((target.x, target.y))
                            }
                        })
                        .or(Err(npc_error)),
                }
            }
        }
    };
    let (target_x, target_y) = match target {
        Ok(target) => target,
        Err(error) => {
            send!(
                writer,
                rejected_player_action(
                    player,
                    ActionKind::BasicAttack,
                    target_id,
                    xlqy3_shared::tr!("普通攻击"),
                    entity_target_reason(error),
                )
            );
            return Ok(false);
        }
    };

    // A forced swing faces the clicked cell, not the victim it found there.
    let (target_x, target_y) = forced_point.unwrap_or((target_x, target_y));

    enter_current_stand_state_in(player, world);
    player.move_direction = movement::source_direction_from_vector(
        i32::from(target_x) - i32::from(player.x),
        i32::from(target_y) - i32::from(player.y),
    );
    let action = if forced_point.is_some() && player.is_body_transformed() {
        SOURCE_NPC_ATTACK_ACTION
    } else if rand::random::<bool>() {
        13
    } else {
        14
    };
    player.basic_attack_forced = forced_point.is_some();
    player.basic_attack_target = target_id.to_string();
    player.basic_attack_phase = BASIC_ATTACK_WINDING_UP;
    player.basic_attack_action = action;
    player.basic_attack_cycle_started = Some(now);
    player.basic_attack_action_until = Some(now + BASIC_ATTACK_ANIMATION);
    player.basic_attack_deadline = Some(now + BASIC_ATTACK_WIND_UP);

    let accepted = player_action_result(
        player,
        ActionKind::BasicAttack,
        ActionResultKind::Accepted,
        target_id,
        basic_attack_ability(action),
        target_x,
        target_y,
        "",
        0,
        &player.map,
        "",
    );
    world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            if let Some(online) = world.online.get_mut(&player.name) {
                online.move_direction = player.move_direction;
                online.move_running = false;
            }
            if let Some(map) = world.maps.get(&player.map) {
                map.broadcast(accepted.clone());
            }
        })
    });
    send!(writer, accepted);
    Ok(true)
}

pub(crate) fn next_basic_attack_deadline(player: &PlayerState) -> Option<Instant> {
    player.basic_attack_deadline
}

pub(crate) fn next_skill_deadline(player: &PlayerState) -> Option<Instant> {
    player
        .pending_skill_cast
        .as_ref()
        .map(|cast| cast.ready_at)
        .into_iter()
        .chain(player.skill_release_tail.as_ref().map(|tail| tail.ends_at))
        .chain(
            player
                .pending_skill_impacts
                .iter()
                .map(|impact| impact.impact_at),
        )
        .min()
}


/// Enter the post-swing wait (`m_AttackTimer`) without a hit.
pub(super) fn recover_after_swing(player: &mut PlayerState, now: Instant) {
    let cycle_started = player.basic_attack_cycle_started.unwrap_or(now);
    player.basic_attack_phase = BASIC_ATTACK_RECOVERING;
    player.basic_attack_deadline =
        Some(cycle_started + BASIC_ATTACK_ANIMATION + BASIC_ATTACK_RECOVERY);
}

pub(super) async fn advance_basic_attack_inner(
    now: Instant,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<Vec<crate::combat::AttackPublication>> {
    let mut publications = Vec::new();
    let Some(deadline) = player.basic_attack_deadline else {
        return Ok(publications);
    };
    if deadline > now {
        return Ok(publications);
    }

    match player.basic_attack_phase {
        BASIC_ATTACK_WINDING_UP => {
            let target_id = player.basic_attack_target.clone();
            let action = player.basic_attack_action;
            if player.dead || player.is_mounted() {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        clear_basic_attack(player);
                    })
                })
                .await;
                send!(
                    writer,
                    rejected_player_action(
                        player,
                        ActionKind::BasicAttack,
                        &target_id,
                        basic_attack_ability(action),
                        "invalid-state",
                    )
                );
                return Ok(publications);
            }
            // A forced swing at empty ground still plays out; it hits nobody.
            if player.basic_attack_forced && target_id.is_empty() {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        recover_after_swing(player, now);
                    })
                })
                .await;
                return Ok(publications);
            }

            let player_target = target_id.starts_with("entity/player/");
            let summon_target = target_id.starts_with("entity/summon/");
            let validation = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    if player_target {
                        world
                            .validate_basic_player_target(
                                &player.map,
                                player.x,
                                player.y,
                                &target_id,
                            )
                            .and_then(|target| {
                                let pk_mode =
                                    world.maps.get(&player.map).map_or(1, |map| map.pk_mode);
                                let same_party =
                                    world.players_share_party(&player.name, &target.name);
                                crate::social::can_pk(
                                    target,
                                    player,
                                    pk_mode,
                                    &world.data.pk_rules,
                                    same_party,
                                )
                                .then_some(())
                                .ok_or(EntityTargetError::InvalidState)
                            })
                    } else if summon_target {
                        world
                            .validate_basic_summon_target(player, &target_id)
                            .map(|_| ())
                    } else {
                        world
                            .validate_basic_attack_target(
                                &player.map,
                                player.x,
                                player.y,
                                &target_id,
                            )
                            .map(|_| ())
                    }
                })
            })
            .await;
            if let Err(error) = validation {
                // The forced swing's victim walked away: a miss, not a refusal.
                if player.basic_attack_forced {
                    world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |_, player| {
                            recover_after_swing(player, now);
                        })
                    })
                    .await;
                    return Ok(publications);
                }
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        clear_basic_attack(player);
                    })
                })
                .await;
                send!(
                    writer,
                    rejected_player_action(
                        player,
                        ActionKind::BasicAttack,
                        &target_id,
                        basic_attack_ability(action),
                        entity_target_reason(error),
                    )
                );
                return Ok(publications);
            }

            if player_target {
                if world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        process_pvp_basic_attack_in(
                            &target_id,
                            player,
                            job_world,
                            basic_attack_ability(action),
                        )
                    })
                })
                .await?
                {
                    // Weapon wear (SubWeaponWear) may have changed durability.
                    send!(writer, inventory_update(player));
                    let cycle_started = player.basic_attack_cycle_started.unwrap_or(now);
                    world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |_, player| {
                            player.basic_attack_phase = BASIC_ATTACK_RECOVERING;
                        })
                    })
                    .await;
                    world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |_, player| {
                            player.basic_attack_deadline = Some(
                                cycle_started + BASIC_ATTACK_ANIMATION + BASIC_ATTACK_RECOVERY,
                            );
                        })
                    })
                    .await;
                } else if player.basic_attack_forced {
                    world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |_, player| {
                            recover_after_swing(player, now);
                        })
                    })
                    .await;
                } else {
                    world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |_, player| {
                            clear_basic_attack(player);
                        })
                    })
                    .await;
                    send!(
                        writer,
                        rejected_player_action(
                            player,
                            ActionKind::BasicAttack,
                            &target_id,
                            basic_attack_ability(action),
                            "invalid-target-or-state",
                        )
                    );
                }
            } else if let Some(mut result) = if summon_target {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        process_summon_target_attack_in(
                            &target_id,
                            player,
                            job_world,
                            ActionKind::BasicAttack,
                            basic_attack_ability(action),
                        )
                    })
                })
                .await?
            } else {
                process_attack(
                    &target_id,
                    player,
                    world,
                    ActionKind::BasicAttack,
                    basic_attack_ability(action),
                )
                .await?
            } {
                // `process_attack` applies the actor's kill credit directly
                // to this authenticated PlayerState. Remote/team recipients
                // pass through `advance_combat_reward` below, but the actor
                // does not; run the same hash-pinned Moon Box completion edge
                // here before the enclosing transaction is serialized.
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
                send!(writer, result.action_result.clone());
                for event in result.direct_events.drain(..) {
                    send!(writer, event);
                }
                if let Some(advance) = &moon_box_recheck {
                    let task_data = world_job::on_world(world, |job_world| {
                        std::sync::Arc::clone(&job_world.data)
                    })
                    .await;
                    for message in moon_box_recheck_direct_messages(player, &task_data, advance) {
                        send!(writer, message);
                    }
                }
                send!(writer, state_update(player, world).await);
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
                if let Some(publication) = result.publication.as_mut() {
                    if let Some(advance) = &moon_box_recheck {
                        for message in moon_box_recheck_public_messages(advance) {
                            publication.push_public_event(message);
                        }
                    }
                }
                if let Some(publication) = result.publication.take() {
                    publications.push(publication);
                }
                let hit = &result.action_result;
                publications.extend(pet_splash::strike(hit, player, world, writer).await?);

                if result.killed {
                    world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |_, player| {
                            clear_basic_attack(player);
                        })
                    })
                    .await;
                } else {
                    let cycle_started = player.basic_attack_cycle_started.unwrap_or(now);
                    world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |_, player| {
                            player.basic_attack_phase = BASIC_ATTACK_RECOVERING;
                        })
                    })
                    .await;
                    world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |_, player| {
                            player.basic_attack_deadline = Some(
                                cycle_started + BASIC_ATTACK_ANIMATION + BASIC_ATTACK_RECOVERY,
                            );
                        })
                    })
                    .await;
                }
            } else if player.basic_attack_forced {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        recover_after_swing(player, now);
                    })
                })
                .await;
            } else {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        clear_basic_attack(player);
                    })
                })
                .await;
                send!(
                    writer,
                    rejected_player_action(
                        player,
                        ActionKind::BasicAttack,
                        &target_id,
                        basic_attack_ability(action),
                        "invalid-target-or-state",
                    )
                );
            }
        }
        BASIC_ATTACK_RECOVERING => {
            let target_id = player.basic_attack_target.clone();
            // `m_Object = NULL` (GameMain.cpp:667): a forced swing never repeats.
            let forced = player.basic_attack_forced;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    clear_basic_attack(player);
                })
            })
            .await;
            if forced {
                return Ok(publications);
            }
            let _ = {
                let mut job_out = Out::new();
                let result = world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        let writer = &mut job_out;
                        repeat_swing::begin(job_world, player, &target_id, now, writer)
                    })
                })
                .await;
                writer.append(&mut job_out);
                result
            }?;
        }
        _ => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    clear_basic_attack(player)
                })
            })
            .await
        }
    }
    Ok(publications)
}

/// Advance one server-owned basic-attack deadline and commit any durable
/// reward before its direct result is released to the connection.
pub(crate) async fn advance_basic_attack(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    writer: &mut Out,
) -> Result<()> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    let before = player.clone();
    let before_durable = serde_json::to_vec(player)?;
    let mut response = Out::new();
    let now = world_job::on_world(world, |job_world| job_world.simulation_clock.now()).await;
    let publications = match advance_basic_attack_inner(now, player, world, &mut response).await {
        Ok(publications) => publications,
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
    let task_data =
        world_job::on_world(world, |job_world| std::sync::Arc::clone(&job_world.data)).await;
    if let Err(error) = coalesce_buffered_task_snapshot(
        &mut response,
        player,
        &task_data,
        player.task_state.transition_seq != before.task_state.transition_seq,
    ) {
        for publication in publications.iter().rev() {
            publication.rollback(world).await;
        }
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                restore_authenticated_player_in(player, &before, job_world)
            })
        })
        .await;
        return Err(error);
    }

    let after_durable = match serde_json::to_vec(player) {
        Ok(after) => after,
        Err(error) => {
            for publication in publications.iter().rev() {
                publication.rollback(world).await;
            }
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
            {
                if world.online.contains_key(&player.name) {
                    world.online.insert(player.name.clone(), player.clone());
                }
            }
        })
        .await;
        job_result
    }
    if before.dead != player.dead || before.map != player.map {
        // The combat object is a scene pointer; death and map loads drop it.
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                player.combat_object.clear();
            })
        })
        .await;
        let mut world = world.lease().await;
        if before.map != player.map {
            if let Some(map) = world.maps.get(&before.map) {
                map.broadcast(S2cMsg::NpcDespawned {
                    id: crate::world::player_entity_id(&player.name),
                });
            }
        }
        if world.online.contains_key(&player.name) {
            world.online.insert(player.name.clone(), player.clone());
        }
        if let Some(map) = world.maps.get(&player.map) {
            let event = if before.map != player.map {
                S2cMsg::NpcSpawned {
                    npc: crate::world::player_view(player, &world.data),
                }
            } else {
                S2cMsg::NpcChanged {
                    npc: crate::world::player_view(player, &world.data),
                }
            };
            map.broadcast(event);
        }
    }
    crate::session::outgoing::push_batch(writer, &mut response);
    for publication in publications {
        publication.publish(world).await;
    }
    Ok(())
}

/// Whether the character's save is no longer what it was.
pub(super) fn save_differs(before: &PlayerState, player: &PlayerState) -> Result<bool> {
    Ok(serde_json::to_vec(before)? != serde_json::to_vec(player)?)
}

