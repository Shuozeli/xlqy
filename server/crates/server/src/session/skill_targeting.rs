use super::*;

/// Advance the next connection-local preparation/projectile deadline.
///
/// Released damage and rewards reserve world mutations exactly like the
/// basic-attack timer. Durable resource, inventory, cooldown, EXP, and task
/// changes commit before direct or map-visible results.
pub(crate) async fn advance_skill_deadline(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    let before = player.clone();
    let task_transition_before = player.task_state.transition_seq;
    let mut response = Out::new();
    let mut publications = Vec::new();
    let mut player_state_publications = Vec::new();
    let mut session_relocation_publications = Vec::new();
    let (now, cast, task_data) = world_job::on_world(world, |job_world| {
        let now = job_world.simulation_clock.now();
        let data = std::sync::Arc::clone(&job_world.data);
        let cast = world_job::run_leased(job_world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                if player
                    .pending_skill_cast
                    .as_ref()
                    .is_some_and(|cast| cast.ready_at <= now)
                {
                    player.pending_skill_cast.take()
                } else {
                    None
                }
            })
        });
        (now, cast, data)
    })
    .await;

    // Objects that fly on without hitting anything change nothing that is
    // saved; then the character is not written out twice to compare it.
    let mut may_change_the_save = cast.is_some();
    if let Some(cast) = cast {
        let position_before_release = (player.x, player.y);
        if let Err(error) = release_source_skill(
            cast,
            now,
            player,
            world,
            &mut response,
            &mut publications,
            &mut player_state_publications,
        )
        .await
        {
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
        if (player.x, player.y) != position_before_release
            && visibility.needs_refresh(&player.map, player.x, player.y)
        {
            if let Err(error) = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    prepare_source_skill_visibility_refresh_in(
                        player,
                        visibility,
                        job_world,
                        &mut response,
                        &mut session_relocation_publications,
                    )
                })
            })
            .await
            {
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
        }
    }

    let mut due = Vec::new();
    if !player.pending_skill_impacts.is_empty() {
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                player.pending_skill_impacts.retain(|impact| {
                    if impact.impact_at <= now {
                        due.push(impact.clone());
                        false
                    } else {
                        true
                    }
                });
            })
        })
        .await;
    }
    let had_impacts = !due.is_empty();
    match apply_source_skill_impacts(due, player, world, &mut response, &mut publications).await {
        Ok(struck) => may_change_the_save |= struck,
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
            return Err(error);
        }
    }
    let tail_finished = player
        .skill_release_tail
        .as_ref()
        .is_some_and(|tail| tail.ends_at <= now)
        && world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                skill_release::finish_due(player, now)
            })
        })
        .await;
    if tail_finished {
        let stand = S2cMsg::PlayerStand {
            id: crate::world::player_entity_id(&player.name),
            x: player.x,
            y: player.y,
            direction: player.move_direction,
            appearance_action: 0,
            contact_name: String::new(),
        };
        send!(&mut response, stand.clone());
        publications.push(WorldMutationPublication::MapEvent(MapEventPublication {
            map_id: player.map.clone(),
            event: stand,
        }));
        send!(
            &mut response,
            projection::state_update_with(player, &task_data)
        );
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
    }
    if had_impacts {
        send!(
            &mut response,
            projection::state_update_with(player, &task_data)
        );
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
    }

    if let Err(error) = coalesce_buffered_task_snapshot(
        &mut response,
        player,
        &task_data,
        player.task_state.transition_seq != task_transition_before,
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

    may_change_the_save |= tail_finished;
    #[cfg(test)]
    assert!(
        may_change_the_save || !save_differs(&before, player)?,
        "a flight that struck nothing changed the save"
    );
    let durable_changed = match may_change_the_save
        .then(|| save_differs(&before, player))
        .unwrap_or(Ok(false))
    {
        Ok(changed) => changed,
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
            return Err(error);
        }
    };
    if durable_changed || !publications.is_empty() || !player_state_publications.is_empty() {
        world_job::on_world(world, |job_world| {
            if durable_changed {
                job_world.snapshot_player_nonblocking(account, revision, player);
                synchronize_source_client_variables(job_world, player);
                if job_world.online.contains_key(&player.name) {
                    job_world.online.insert(player.name.clone(), player.clone());
                }
            }
            for publication in publications {
                publication.publish_in(job_world);
            }
            for mut publication in player_state_publications {
                publication.adopt_committed(player);
                publication.publish_in(&before, job_world);
            }
        })
        .await;
    }

    crate::session::outgoing::push_batch(writer, &mut response);
    for publication in session_relocation_publications {
        publication.publish(map_rx, visibility);
    }
    Ok(())
}


pub(super) fn source_skill_entry_index(
    player: &PlayerState,
    skill_id: &str,
    skill_name: &str,
) -> Option<usize> {
    if !skill_id.is_empty() {
        return player.skills.iter().position(|entry| {
            entry.skill_id == skill_id && (skill_name.is_empty() || entry.name == skill_name)
        });
    }
    let mut matches = player
        .skills
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.name == skill_name);
    let first = matches.next().map(|(index, _)| index)?;
    matches.next().is_none().then_some(first)
}

pub(super) fn validate_source_skill_target_in(
    player: &PlayerState,
    world: &mut crate::world::World,
    template: &crate::skills::SkillTemplate,
    level: &crate::skills::SkillLevel,
    target_id: &str,
    target_x: u16,
    target_y: u16,
) -> std::result::Result<(String, u16, u16), &'static str> {
    let target_code = template.target_code.parse::<u8>().unwrap_or(0);
    if target_code == 1 && target_id.is_empty() {
        return Err("target-required");
    }
    if target_code == 0 {
        if level.effects.get("move").is_some_and(|value| *value > 0)
            && !crate::skills::source_teleport_in_range(player.x, player.y, target_x, target_y)
        {
            return Err("teleport-out-of-range");
        }
        return Ok((String::new(), target_x, target_y));
    }
    if target_id.is_empty() {
        return Ok((String::new(), target_x, target_y));
    }

    let function = crate::skills::source_skill_function(template);
    let offensive = function.is_some_and(crate::skills::SourceSkillFunction::is_offensive);
    let (resolved_x, resolved_y) = {
        if offensive {
            if target_id.starts_with("entity/summon/") {
                let target = world
                    .validate_summon_attack_target(player, target_id)
                    .map_err(entity_target_reason)?;
                if !crate::skills::source_magic_target_in_range(
                    player.x, player.y, target.x, target.y,
                ) {
                    return Err("out-of-range");
                }
                (target.x, target.y)
            } else {
                match world.validate_skill_enemy_target(&player.map, player.x, player.y, target_id)
                {
                    Ok(target) => (target.x, target.y),
                    // Source KmSpc::UseSkill / RecvSpcMagic cast a single-target
                    // attack at a talk NPC or another player like at a monster
                    // (cost, cooldown, animation); `combat::can_damage` keeps
                    // every hit off such a target.
                    Err(
                        crate::world::EntityTargetError::WrongKind
                        | crate::world::EntityTargetError::WrongInteraction
                        | crate::world::EntityTargetError::UnknownOrCrossMapEntity,
                    ) => world
                        .validate_skill_harmless_target(
                            &player.map,
                            &player.name,
                            player.x,
                            player.y,
                            target_id,
                        )
                        .map_err(entity_target_reason)?,
                    Err(error) => return Err(entity_target_reason(error)),
                }
            }
        } else if target_id == crate::world::player_entity_id(&player.name) {
            if function == Some(crate::skills::SourceSkillFunction::Relive) || player.dead {
                return Err("invalid-target-state");
            }
            (player.x, player.y)
        } else {
            let target = world
                .validate_skill_player_target(
                    &player.map,
                    player.x,
                    player.y,
                    target_id,
                    function == Some(crate::skills::SourceSkillFunction::Relive),
                )
                .map_err(entity_target_reason)?;
            (target.x, target.y)
        }
    };

    if template.move_code == 30
        && !crate::skills::source_lock_region_in_range(player.x, player.y, resolved_x, resolved_y)
    {
        return Err("out-of-range");
    }
    let locked_destination = matches!(template.move_code, 10..=15 | 30);
    Ok((
        target_id.to_string(),
        if locked_destination {
            resolved_x
        } else {
            target_x
        },
        if locked_destination {
            resolved_y
        } else {
            target_y
        },
    ))
}

#[derive(Debug, Default)]
pub(super) struct SourceSkillImpactTargets {
    pub(super) target_ids: Vec<String>,
    /// Monsters inside the object but beyond the 400×300 report range.
    pub(super) resync_npcs: Vec<xlqy3_shared::models::NpcView>,
    pub(super) retire_object: bool,
    pub(super) retire_point: Option<(u16, u16)>,
    pub(super) explode: bool,
}

pub(super) fn source_skill_enemy_impacts_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    template: &crate::skills::SkillTemplate,
    level: &crate::skills::SkillLevel,
    impact: &PendingSkillImpact,
) -> SourceSkillImpactTargets {
    let Some(map) = world.maps.get(&impact.map_id) else {
        return SourceSkillImpactTargets {
            retire_object: impact.completes_object,
            retire_point: impact
                .completes_object
                .then_some((impact.target_x, impact.target_y)),
            explode: impact.completes_object,
            ..Default::default()
        };
    };
    let locked = matches!(template.move_code, 10..=15 | 30);
    let projectile = crate::skills::source_is_projectile(template.move_code);
    let frame_projectile =
        projectile && impact.projectile_end > 0 && matches!(template.move_code, 1..=5 | 10 | 11);
    let selected_summon = impact.target_id.starts_with("entity/summon/");
    let aoe_range = level.timing.aoe_range.max(8);
    // `CheckVictimDirection` (blade2 KmMagic.cpp:837-860) reads the victim's
    // position with no `NPC_DIE` test, so later waves keep the line through
    // the corpse (the client draws them on it too).
    let tracking_destination = if matches!(template.move_code, 10 | 11) {
        map.npcs
            .iter()
            .find(|npc| npc.id == impact.target_id)
            .map(|npc| (npc.x, npc.y))
            .unwrap_or((impact.target_x, impact.target_y))
    } else {
        (impact.target_x, impact.target_y)
    };
    let blow_victim = match template.move_code {
        0 => map
            .npcs
            .iter()
            .find(|npc| npc.id == impact.target_id)
            .map(|npc| (npc.x, npc.y)),
        12 | 13 | 30 if !impact.target_id.is_empty() => Some((impact.target_x, impact.target_y)),
        _ => None,
    };
    let completed_point = crate::skills::source_blow_point(
        template.move_code,
        template.direction,
        template.position,
        level.timing.projectile_speed,
        impact.geometry_phase,
        impact.actor_x,
        impact.actor_y,
        impact.target_x,
        impact.target_y,
        impact.direction,
        impact.geometry_seed,
        blow_victim,
    );
    // A flying object blows only where `CheckObst` stops it; one that meets
    // nothing on its last step is retired below without a blow.
    let blows_on_completion = impact.completes_object && !frame_projectile;
    let mut outcome = SourceSkillImpactTargets {
        retire_object: impact.completes_object,
        retire_point: blows_on_completion.then_some(completed_point),
        explode: blows_on_completion,
        ..Default::default()
    };
    // The projectile's first collision: (distance along the flight, NPC,
    // hit point, damageable).
    let mut first_block: Option<(
        u32,
        &xlqy3_shared::models::NpcInstance,
        Option<(u16, u16)>,
        bool,
    )> = None;
    for npc in &map.npcs {
        let damageable =
            (crate::combat::can_damage(player, crate::combat::SkillDamageTarget::Npc(npc))
                || (selected_summon
                    && npc.entity_kind == EntityKind::Summon
                    && npc.id == impact.target_id))
                && npc.is_alive();
        // `KmMagic::CheckObst` (blade2 KmMagic.cpp:611-660) stops a player's
        // flying object on the first live `m_NpcList` entry inside its
        // rectangle (`GetInRect`, KmNpcList.cpp:122-132, no 行为 filter), so
        // a talk NPC or task object 接住 the skill and the object blows on
        // it; only `OnMagic`/`RecvNpcBeMagic` decide damage.
        // Remake rule (2026-12-12), unlike the original: a tracking object
        // (移动 10/11) passes everything it cannot damage except its own
        // victim, so chests, ore and talk NPCs on the line do not eat it.
        let tracking = matches!(template.move_code, 10 | 11);
        let blocks = projectile
            && (damageable
                || (source_projectile_blocker(npc) && (!tracking || npc.id == impact.target_id)));
        if !damageable && !blocks {
            continue;
        }
        // MAGIC_LOCK objects (移动 12-15, 30) strike only their victim
        // (`KmMagic::OnMagicBlow`, blade2 KmMagic.cpp:897-907). A tracking
        // object (移动 10/11, MAGIC_TRACE) only steers toward its victim
        // (`CheckVictimDirection`, 837-860) and stops on the first monster
        // along the way. So once the victim dies, a later wave of a three-object skill
        // strikes the next monster on its path.
        if locked && !frame_projectile && npc.id != impact.target_id {
            continue;
        }
        let projectile_hit = if frame_projectile {
            crate::skills::source_projectile_step_hit_point(
                template.move_code,
                impact.geometry_phase,
                crate::skills::first_hit_sample(template.move_code, impact.projectile_begin),
                impact.projectile_end,
                impact.actor_x,
                impact.actor_y,
                tracking_destination.0,
                tracking_destination.1,
                level.timing.projectile_speed,
                aoe_range,
                npc.x,
                npc.y,
            )
        } else {
            None
        };
        let inside_object = if frame_projectile {
            projectile_hit.is_some()
        } else if locked {
            true
        } else {
            crate::skills::source_movement_phase_contains(
                template.move_code,
                impact.geometry_phase,
                impact.actor_x,
                impact.actor_y,
                impact.target_x,
                impact.target_y,
                impact.direction,
                impact.geometry_seed,
                aoe_range,
                level.timing.max_distance,
                npc.x,
                npc.y,
            )
        };
        if !inside_object {
            continue;
        }
        if projectile {
            // CheckObst walks the flight one unit at a time, so the entity
            // met first along the path wins; list order only breaks ties.
            let distance = projectile_hit.map_or(0, |(x, y)| {
                u32::from(x.abs_diff(impact.actor_x)) + u32::from(y.abs_diff(impact.actor_y))
            });
            if first_block
                .as_ref()
                .is_none_or(|(best, ..)| distance < *best)
            {
                first_block = Some((distance, npc, projectile_hit, damageable));
            }
            if !frame_projectile {
                break;
            }
            continue;
        }
        report_source_magic_hit(player, &world, impact, npc, false, &mut outcome);
    }
    if let Some((_, npc, projectile_hit, damageable)) = first_block {
        // `KmMagic::CheckObst` destroys a flying object on its first
        // entity rectangle even if the selected server later rejects the
        // damage report. Do not let the same object pass through that
        // entity and strike another one on a later frame.
        outcome.retire_object = true;
        outcome.retire_point = projectile_hit.or(Some((npc.x, npc.y)));
        outcome.explode = true;
        // A talk NPC is never reported (`KmNpcList::OnMagic` skips it), so
        // it spends no `RecvNpcBeMagic` allowance either.
        if damageable {
            report_source_magic_hit(player, &world, impact, npc, true, &mut outcome);
        }
        return outcome;
    }

    // Nothing caught the object on this step (a dead victim is no longer in
    // `GetInRect`, so later objects fly past its corpse).
    if frame_projectile {
        let blocked_point = crate::skills::source_projectile_step_first_point_where(
            template.move_code,
            impact.geometry_phase,
            impact.projectile_begin,
            impact.projectile_end,
            impact.actor_x,
            impact.actor_y,
            tracking_destination.0,
            tracking_destination.1,
            level.timing.projectile_speed,
            |x, y| {
                world.data.passability.collision_at(&impact.map_id, x, y)
                    == crate::passability::CollisionClass::MapObstacle
            },
        );
        let end = crate::skills::source_projectile_step_endpoint(
            template.move_code,
            impact.geometry_phase,
            impact.projectile_end,
            impact.actor_x,
            impact.actor_y,
            tracking_destination.0,
            tracking_destination.1,
            level.timing.projectile_speed,
        );
        if let Some(blocked_point) = blocked_point {
            outcome.retire_object = true;
            outcome.retire_point = Some(blocked_point);
            outcome.explode = true;
        } else if impact.completes_object {
            // `KmMagic::OnMove` (blade2 KmMagic.cpp:342-365) deletes an
            // object that reached 距离 without hitting anything; only
            // CheckObst hits call MagicBlow.
            outcome.retire_point = end.or(Some(completed_point));
            outcome.explode = false;
        }
    }
    outcome
}

/// A live `m_NpcList` entry that `KmMagic::CheckObst` collides with
/// (`GetInRect` skips only `NPC_DIE`): monsters, talk NPCs and task objects.
/// Pets and summons belong to their owner's list, not `m_NpcList`.
pub(super) fn source_projectile_blocker(npc: &xlqy3_shared::models::NpcInstance) -> bool {
    npc.state != EntityState::Dead
        && npc.relive_timer == 0
        && match npc.entity_kind {
            EntityKind::Enemy => npc.is_alive(),
            EntityKind::FriendlyNpc | EntityKind::TaskObject => true,
            _ => false,
        }
}

/// One `NM_NPC_BEMAGIC` report for `npc` (GameMain.cpp:4396-4438).
pub(super) fn report_source_magic_hit(
    player: &mut PlayerState,
    world: &crate::world::World,
    impact: &PendingSkillImpact,
    npc: &xlqy3_shared::models::NpcInstance,
    projectile: bool,
    outcome: &mut SourceSkillImpactTargets,
) {
    let actor_in_range =
        crate::skills::source_magic_target_in_range(player.x, player.y, npc.x, npc.y);
    let destination_in_range = crate::skills::source_magic_destination_contains(
        impact.target_x,
        impact.target_y,
        npc.x,
        npc.y,
    );
    let path_clear = !projectile
        || world.data.passability.is_segment_passable(
            &impact.map_id,
            impact.actor_x,
            impact.actor_y,
            npc.x,
            npc.y,
            false,
        );
    // `RecvNpcBeMagic` spends the report allowance before it validates
    // the target (GameMain.cpp:4405-4416), so geometry rejections below
    // still consume `m_Check[3]`/`m_Check[4]`.
    if reserve_source_skill_hit(player, &npc.id) {
        match source_magic_report(actor_in_range, destination_in_range, path_clear) {
            SourceMagicReport::Dropped => {}
            SourceMagicReport::Resync => {
                outcome.resync_npcs.push(crate::world::npc_view(npc));
            }
            SourceMagicReport::Hit => outcome.target_ids.push(npc.id.clone()),
        }
    }
}

pub(super) fn begin_source_skill_impact(
    player: &mut PlayerState,
    cast_token: u64,
    geometry_phase: u16,
) -> Option<bool> {
    let Some(budget) = player
        .pending_skill_impact_budgets
        .iter_mut()
        .find(|budget| budget.cast_token == cast_token)
    else {
        return None;
    };
    budget.remaining_impacts = budget.remaining_impacts.saturating_sub(1);
    Some(!budget.retired_objects.contains(&geometry_phase))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SourceMagicReport {
    Dropped,
    Resync,
    Hit,
}

/// `RecvNpcBeMagic` target checks after the allowance (GameMain.cpp:
/// 4428-4438): a monster beyond 260×160 of the cast destination (or behind an
/// obstacle for a projectile) only bumps `m_CheckMagic`; one beyond 400×300
/// of the caster gets `SendNpcRun(Npc, Spc)`, a private position resync of
/// the stale monster (19152-19163), instead of damage.
pub(crate) fn source_magic_report(
    actor_in_range: bool,
    destination_in_range: bool,
    path_clear: bool,
) -> SourceMagicReport {
    if !destination_in_range || !path_clear {
        SourceMagicReport::Dropped
    } else if !actor_in_range {
        SourceMagicReport::Resync
    } else {
        SourceMagicReport::Hit
    }
}

/// `RecvNpcBeMagic` report allowance (GameMain.cpp:4405-4416). The shared
/// pool `m_Check[3]` and the release window `m_Check[6]` gate every report;
/// the report spends one pool hit even when it is refused afterwards. Once
/// the cast's `伤害次数` (`m_Check[4]`) is used, only a repeat on the last
/// recorded target is refused; a different target is accepted without
/// becoming the recorded one.
pub(crate) fn reserve_source_skill_hit(player: &mut PlayerState, target_id: &str) -> bool {
    if player.source_magic_hit_pool <= 0 || player.source_magic_window_secs <= 0 {
        return false;
    }
    player.source_magic_hit_pool -= 1;
    if player.source_magic_repeat_hits <= 0 {
        return player.source_magic_last_target != target_id;
    }
    player.source_magic_repeat_hits -= 1;
    player.source_magic_last_target = target_id.to_string();
    true
}

/// `RecvSpcMagic` (GameMain.cpp:1973-1978): every accepted cast adds its
/// `伤害上限` to the shared report pool, capped at `最大法攻次数` = 10, and
/// reloads the repeat allowance with its `伤害次数`.
pub(crate) fn charge_source_magic_hit_pool(
    player: &mut PlayerState,
    damage_cap: i32,
    damage_hits: i32,
) {
    player.source_magic_hit_pool = player
        .source_magic_hit_pool
        .saturating_add(damage_cap)
        .min(SOURCE_MAX_MAGIC_HITS);
    player.source_magic_repeat_hits = damage_hits;
}

/// `最大法攻次数` / `法术有效时间` defaults (GameMain.cpp:211, 218).
pub(super) const SOURCE_MAX_MAGIC_HITS: i32 = 10;
pub(crate) const SOURCE_MAGIC_WINDOW_SECS: i32 = 3;

pub(super) fn finish_source_skill_impact(player: &mut PlayerState, cast_token: u64) {
    player
        .pending_skill_impact_budgets
        .retain(|budget| budget.cast_token != cast_token || budget.remaining_impacts > 0);
}

pub(super) fn retire_source_skill_object(player: &mut PlayerState, cast_token: u64, geometry_phase: u16) {
    if let Some(budget) = player
        .pending_skill_impact_budgets
        .iter_mut()
        .find(|budget| budget.cast_token == cast_token)
    {
        budget.retired_objects.insert(geometry_phase);
    }
}

