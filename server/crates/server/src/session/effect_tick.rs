use super::*;

pub(crate) async fn wait_for_effect_tick(clock: &dyn SimulationClock, deadline: Instant) {
    clock.sleep_until(deadline).await;
}

pub(crate) async fn next_effect_tick_deadline(
    world: &SharedWorld,
    clock: &dyn SimulationClock,
) -> Instant {
    world_job::on_world(world, |job_world| {
        next_effect_tick_deadline_in(&mut *job_world, clock)
    })
    .await
}

/// [`next_effect_tick_deadline`] on the world itself (inside a world job).
pub(crate) fn next_effect_tick_deadline_in(
    world: &mut crate::world::World,
    clock: &dyn SimulationClock,
) -> Instant {
    let epoch = world.movement_timer_epoch;
    movement::next_global_timer_boundary(epoch, clock.now())
}

/// Advance the original server's one-second `SpcOnTimer` boundary.
///
/// Transient slots stay connection-local and are mirrored into `World::online`
/// for combat. Resource pools and skill cooldowns remain durable and are
/// committed before their client updates are released.
/// Source `AddFriendFavor` (GameMain.cpp:7293): for each team member who is
/// on this player's 好友列表 and online, add `value` when the friendship is
/// mutual; otherwise drop the one-sided entry.
///
/// The source erases a one-sided 好友列表 key and sends 删除好友, so the row
/// leaves the client list too (GameMain.cpp:7316-7320).
pub(super) fn add_source_friend_favor(
    player: &mut PlayerState,
    world: &crate::world::World,
    value: i32,
) -> FriendFavorOutcome {
    const FRIENDS: &str = "好友列表";
    let mut outcome = FriendFavorOutcome::default();
    let Some(party) = world.parties.find_by_member(&player.name) else {
        return outcome;
    };
    let members: Vec<String> = party.present_ids();
    for member in members {
        let listed = player
            .task_state
            .source_values
            .get(FRIENDS)
            .is_some_and(|values| values.contains_key(&member));
        if !listed {
            continue;
        }
        let Some(other) = world.online.get(&member) else {
            continue;
        };
        let mutual = other
            .task_state
            .source_values
            .get(FRIENDS)
            .is_some_and(|values| values.contains_key(&player.name));
        if mutual {
            let before = crate::task_state::source_value(player, FRIENDS, &member);
            let _ = crate::task_state::set_source_value(player, FRIENDS, &member, before + value);
            outcome.favor_changed |=
                crate::task_state::source_value(player, FRIENDS, &member) != before;
        } else {
            set_ordinary_friend(player, &member, false);
            outcome.removed.push(member);
        }
    }
    outcome
}

/// `removed` names the one-sided friends dropped; `favor_changed` reports a
/// raised 好感, which the source pushes with `NM_SPC_FRIEND`
/// (GameMain.cpp:7310-7314).
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct FriendFavorOutcome {
    pub(super) removed: Vec<String>,
    pub(super) favor_changed: bool,
}

pub(crate) async fn advance_effect_tick(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    advance_effect_tick_inner(
        account,
        revision,
        player,
        world,
        storage_url,
        writer,
        map_rx,
        visibility,
    )
    .await?;
    // Timer grants (采集/挖矿/剥取, 制造, item use) committed this second:
    // show their RecvSpcGetItem lines now instead of on the next callback.
    let receipts = world_job::run(world, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            let receipts = assistant_statistics::drain_receipts(player, &mut *w);
            if receipts.statistics_changed {
                w.snapshot_player_nonblocking(account, revision, player);
            }
            receipts
        })
    })
    .await;
    receipts.deliver(writer).await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn advance_effect_tick_inner(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    // Grants queued by already-committed events (characters parked by a takeover
    // have no per-iteration hook) become ledger rows first.
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            crate::rewards::session::flush_pending_grants_in(player, job_world)
        })
    })
    .await;
    let before = player.clone();
    let before_durable = serde_json::to_vec(player)?;
    let before_resources = (player.life, player.thew, player.mana, player.dander);
    let before_skills = player.skills.clone();
    let task_transition_before = player.task_state.transition_seq;
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            player.skill_cast_attempts_this_second = 0;
        })
    })
    .await;
    // SpcOnTimer `m_Check[6]--` (GameMain.cpp:12098-12102).
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            player.source_magic_window_secs = (player.source_magic_window_secs - 1).max(0);
        })
    })
    .await;
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            player.online_time_secs = player.online_time_secs.saturating_add(1);
        })
    })
    .await;
    // The source looks at the date once a minute. Until then the work of a new
    // day counted for yesterday and was erased (fix list E37).
    let daily_reset = match world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            let now_ms = job_world.simulation_clock.unix_time_ms();
            let today = crate::inventory::source_local_day_at(now_ms);
            crate::task_state::reset_daily_values(player, today)
        })
    })
    .await
    {
        Ok(outcome) => outcome,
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
    let minute_boundary = player.online_time_secs.rem_euclid(60) == 0;
    let mut activity_messages = Vec::new();
    if minute_boundary {
        let (today, data) = {
            // A world job (stage 3a-5, `session::world_job`).
            let job_result = world_job::on_world(world, |job_world| {
                let world = &mut *job_world;
                {
                    (
                        crate::inventory::source_local_day_at(
                            world.simulation_clock.unix_time_ms(),
                        ),
                        std::sync::Arc::clone(&world.data),
                    )
                }
            })
            .await;
            job_result
        };
        // 活跃度: online minutes (5 points per full hour, two hours a day),
        // 循环任务 catch-up, and 元神 minted from capped EXP to the ledger.
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                crate::rewards::tick_online_minute(player, data.goals.as_deref(), today);
            })
        })
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                crate::rewards::reconcile_cycle(player, data.goals.as_deref(), today);
            })
        })
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                crate::rewards::queue_exp_conversion_grant(player, today);
            })
        })
        .await;
        // 离线挂机 efficiency sample of this minute; today's 每日任务.
        activity_messages = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                afk_requests::minute_in(player, job_world, today)
            })
        })
        .await;
    }
    for text in activity_messages {
        send!(
            writer,
            S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text,
            }
        );
    }
    let items_taken = v3::take_items(player, world, writer, minute_boundary).await;
    // 通天塔: a week that ended (Sunday 24:00) is paid by mail, also to a
    // character that was away at that time.
    let tower_week_paid = if minute_boundary {
        let paid = instance::refresh_tower_progress(player, world).await?;
        write_s2c_messages(writer, &paid)?;
        !paid.is_empty()
    } else {
        false
    };
    let flag_outcome = if minute_boundary {
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                crate::source_flags::tick_minute(player)
            })
        })
        .await
    } else {
        crate::source_flags::MinuteOutcome::default()
    };
    // Source SpcTimer `m_OnlineTime % 600 == 0` (GameMain.cpp:12264-12269):
    // AddFriendFavor(Spc, 1) and natural armour wear SubEquipWear(Spc, 0,
    // TRUE) run at the ten-minute boundary below (`ten_minute_wear`).
    // SpcOnTimer returns for a dead character before every periodic block.
    if minute_boundary && !player.dead {
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                crate::world_chat::tick_minute(player);
            })
        })
        .await;
    }
    // The timed 灵泉 buff on pets runs out with the local day (minute check).
    let spring_expired = if minute_boundary {
        let today = {
            // A world job (stage 3a-5, `session::world_job`).
            let job_result = world_job::on_world(world, |job_world| {
                let world = &mut *job_world;
                crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms())
            })
            .await;
            job_result
        };
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                crate::pet_mount::spring::expire(player, today)
            })
        })
        .await
    } else {
        Vec::new()
    };
    for pet in &spring_expired {
        send!(
            writer,
            S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: crate::pet_mount::spring::expiry_message(pet),
            }
        );
    }
    if !spring_expired.is_empty() {
        send!(writer, inventory_update(player));
    }
    let ten_minute_wear = if player.online_time_secs.rem_euclid(600) == 0 && !player.dead {
        // A world job (stage 3a, `session::world_job`).
        let mut job_out = Out::new();
        let job_result = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                let w = &mut *job_world;
                let writer = &mut job_out;
                let favor = add_source_friend_favor(player, &w, 1);
                if favor.favor_changed || !favor.removed.is_empty() {
                    if let Some(online) = w.online.get_mut(&player.name) {
                        online.friends.clone_from(&player.friends);
                        online.task_state.clone_from(&player.task_state);
                    }
                    for name in &favor.removed {
                        send!(
                            writer,
                            xlqy3_shared::chat_channel::social_line(xlqy3_shared::tr!(
                                "{}已不是你的好友",
                                name
                            ))
                        );
                    }
                    send!(writer, friend_list_message(&w, player));
                }
                // `m_Check[10]++`: one more free world-chat line.
                crate::world_chat::grant_free_world_line(player);
                {
                    // SubEquipWear(Spc, 0, TRUE): natural wear adds each piece's 单位伤害.
                    crate::combat::apply_source_armour_wear(player, &w.data.items, 0, true)
                }
            })
        })
        .await;
        writer.append(&mut job_out);
        job_result
    } else {
        crate::equipment::WeaponWearOutcome::default()
    };
    // `m_OnlineTime % 3600`: AddGroupExp(Spc, 1) for members at level 20+.
    if player.online_time_secs.rem_euclid(3_600) == 0
        && !player.dead
        && !player.guild_name.is_empty()
        && player.level >= crate::guild::SOURCE_HOURLY_GUILD_EXP_LEVEL
    {
        // A world job (stage 3a-5, `session::world_job`).
        let job_result = world_job::on_world(world, |job_world| {
            let w = &mut *job_world;
            let guild_name = player.guild_name.clone();
            {
                if let Some(leveled) = w.guilds.add_source_member_exp(&guild_name, &player.name, 1)
                {
                    w.snapshot_guilds_nonblocking();
                    w.publish_guild_info(&guild_name);
                    if leveled {
                        let notice = xlqy3_shared::chat_channel::guild_notice(
                            &guild_name,
                            xlqy3_shared::tr!("帮派升级了"),
                        );
                        if let Some(guild) = w.guilds.guilds.get(&guild_name) {
                            for member in &guild.member_order {
                                w.mailboxes.messages.post(member, notice.clone());
                            }
                        }
                    }
                }
            }
        })
        .await;
        job_result
    }
    if ten_minute_wear.durability_changed {
        send!(writer, inventory_update(player));
    }

    let (effect_changed, effect_inventory_changed, resource_maxima, feud_lock_expired_msg) = {
        // A world job (stage 3a, `session::world_job`).
        let job_result = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                let world = &mut *job_world;
                if flag_outcome.attributes_changed {
                    crate::equipment::recalculate_player(
                        player,
                        &world.data.items,
                        crate::inventory::source_local_day(),
                    );
                    crate::effects::clamp_player_resources(player, &world.data.skills);
                }
                if flag_outcome.leveled_up {
                    crate::effects::refill_player_resources_to_effective_max(
                        player,
                        &world.data.skills,
                    );
                }
                let result = crate::effects::tick_player_effects_with_item_catalogue(
                    player,
                    &world.data.skills,
                    &world.data.items,
                    1,
                );
                let now_ms = world.simulation_clock.unix_time_ms();
                let enchants =
                    crate::v3_service::refresh_enchants(player, &world.data.items, now_ms);
                let feud_lock_expired = crate::social::tick_feud_lock(player, 1_000);
                let slip = world.data.mounts.correct_speed(player);
                let stats = crate::effects::effective_player_stats(player, &world.data.skills);
                {
                    (
                        result.changed || enchants || slip || feud_lock_expired,
                        result.inventory_changed || enchants,
                        [
                            stats.life_max,
                            stats.thew_max,
                            stats.mana_max,
                            stats.dander_max,
                        ],
                        feud_lock_expired.then(|| world.data.pk_rules.pk_update_msg(player)),
                    )
                }
            })
        })
        .await;
        job_result
    };
    if let Some(pk_msg) = feud_lock_expired_msg {
        send!(writer, pk_msg);
        send!(
            writer,
            xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!(
                "仇杀锁定时间已结束，现在可以切换回和平模式"
            ))
        );
    }
    // Windows consumes the cash-shop reserve banks after ordinary recovery
    // effects, using only the amount still missing from each current pool.
    let recovery_outcome = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            crate::recovery::tick_with_maxima(player, resource_maxima)
        })
    })
    .await;
    let mut partner_life_changed = false;
    if !player.dead && !player.partner.is_empty() && !player.flower.is_empty() {
        let bonus = world_job::run(world, player, |w, job_player| {
            world_job::with_player(w, job_player, |w, player| {
                crate::social::partner_life_bonus(player, w.online.get(&player.partner))
            })
        })
        .await;
        if bonus > 0 {
            let life_before = player.life;
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    player.life =
                        crate::effects::source_add_resource(player.life, bonus, resource_maxima[0]);
                })
            })
            .await;
            partner_life_changed = player.life != life_before;
        }
    }
    let vending_fee = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            let cause = job_world.because(player, Kind::StallFee);
            let fee = crate::vending::tick_fee(player, crate::inventory::source_local_day());
            job_world.because_no_more(player, cause);
            fee
        })
    })
    .await;
    let item_use_ready = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            item_preparation::advance_timer(player)
        })
    })
    .await;
    let (resource_action_ready, completed_craft) =
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                let resource_action_ready =
                    if let Some(pending) = player.pending_resource_action.as_mut() {
                        pending.ticks_remaining = pending.ticks_remaining.saturating_sub(1);
                        pending.ticks_remaining == 0
                    } else {
                        false
                    };
                let completed_craft = if let Some(pending) = player.pending_craft.as_mut() {
                    pending.ticks_remaining = pending.ticks_remaining.saturating_sub(1);
                    if pending.ticks_remaining == 0 {
                        Some(player.pending_craft.take().expect("completed craft timer"))
                    } else {
                        None
                    }
                } else {
                    None
                };
                (resource_action_ready, completed_craft)
            })
        })
        .await;
    let craft_outcome = {
        if let Some(pending) = completed_craft {
            // A world job (stage 3a, `session::world_job`).
            let job_result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    let world = &mut *job_world;
                    let recipe = Cause::of(Kind::Craft, &pending.recipe);
                    let cause = world.because(player, recipe);
                    let outcome = crate::crafting::execute_guarded(
                        pending.action,
                        &pending.recipe,
                        player,
                        &world.data.crafting,
                        &world.data.items,
                        crate::inventory::source_local_day(),
                        &mut rand::thread_rng(),
                        pending.discard_guard,
                    );
                    world.because_no_more(player, cause);
                    let remaining = pending.quantity_remaining.saturating_sub(1);
                    {
                        if outcome.ok && remaining > 0 {
                            player.pending_craft = Some(PendingCraft {
                                discard_guard: pending.discard_guard,
                                action: pending.action,
                                recipe: pending.recipe,
                                ticks_remaining: crate::crafting::SOURCE_CRAFT_DELAY_SECONDS,
                                quantity_remaining: remaining,
                            });
                            Some((outcome, remaining))
                        } else {
                            Some((outcome, 0))
                        }
                    }
                })
            })
            .await;
            job_result
        } else {
            None
        }
    };
    let (objective_result, party_members) = {
        // A world job (stage 3a, `session::world_job`).
        let job_result = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                let world = &mut *job_world;
                let cause = world.because(player, Kind::Quest);
                let result = world
                    .data
                    .task_objectives
                    .materialize_item_requirements(player, &world.data.items)
                    .and_then(|_| {
                        world
                            .data
                            .task_objectives
                            .materialize_timer_requirements(player)
                    });
                world.because_no_more(player, cause);
                let party_members = world
                    .parties
                    .find_by_member(&player.name)
                    .map(|party| party.members().len())
                    .unwrap_or(0);
                (result, party_members)
            })
        })
        .await;
        job_result
    };
    let objective_result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            objective_result
                .and_then(|_| crate::task_objectives::reconcile_item_progress(player))
                .and_then(|_| crate::task_objectives::reconcile_source_kill_counters(player))
                .and_then(|_| {
                    crate::task_objectives::reconcile_party_progress(player, party_members)
                })
                .and_then(|_| crate::task_objectives::advance_timers(player, 1))
        })
    })
    .await;
    if let Err(error) = objective_result {
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                restore_authenticated_player_in(player, &before, job_world)
            })
        })
        .await;
        return Err(error);
    }
    let pet_recovery_changed = if player.entity_state == EntityState::Sit && !player.dead {
        let recovery = world_job::run(world, player, |world, job_player| {
            world_job::with_player(world, job_player, |world, player| {
                world
                    .maps
                    .get(&player.map)
                    .and_then(|map| map.standing_pet_recovery(&player.name))
            })
        })
        .await;
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                recovery.is_some_and(|(before_life, after_life)| {
                    player.inventory.equip[9].as_mut().is_some_and(|pet| {
                        if pet.kind == 8 && pet.pet_life == before_life {
                            pet.pet_life = after_life;
                            true
                        } else {
                            false
                        }
                    })
                })
            })
        })
        .await
    } else {
        false
    };
    // 宠物灵泉回血 (pet/mount progression): while the timed 灵泉 buff lasts
    // the equipped live pet heals a flat amount every few seconds.
    let spring_changed = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            let today =
                crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms());
            world.data.items.pet_mount_rules().is_some_and(|rules| {
                crate::pet_mount::spring::tick_player(
                    player,
                    &world.data.items,
                    &rules.spring,
                    today,
                )
            })
        })
    })
    .await;
    // 神兽自动回血 (owner request 2026-11-26): a summoned live 神兽 regains a
    // fixed amount every second, in or out of combat. Runs after the 打坐
    // and 灵泉 heals of this second, on the life any owned-pet hit already
    // committed; a pet killed earlier (life 0) stays dead.
    let divine_regen = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            let summoned = world.maps.get(&player.map).is_some_and(|map| {
                map.npcs.iter().any(|npc| {
                    npc.entity_kind == EntityKind::Pet
                        && npc.owner_name == player.name
                        && npc.hp > 0
                })
            });
            crate::pet_mount::divine_regen::tick_player(player, &world.data.items, summoned).map(
                |life| {
                    let bag =
                        crate::pet_mount::divine_regen::shows_in_bag(player, &world.data.items);
                    (life, bag)
                },
            )
        })
    })
    .await;
    let divine_regen_in_bag = divine_regen.is_some_and(|(_, bag)| bag);
    let divine_regen = divine_regen.map(|(life, _)| life);
    let divine_regen_changed = divine_regen.is_some();
    let task_state_changed = player.task_state.transition_seq != task_transition_before;
    let vending_changed = matches!(
        vending_fee,
        crate::vending::FeeOutcome::Charged(_) | crate::vending::FeeOutcome::Stopped
    );
    let changed = effect_changed
        || recovery_outcome.changed()
        || flag_outcome.changed
        || tower_week_paid
        || items_taken
        || craft_outcome.is_some()
        || vending_changed
        || task_state_changed
        || pet_recovery_changed
        || spring_changed
        || divine_regen_changed
        // SpcOnTimer 花名夫妻自动回复生命 (GameMain.cpp:11946-11961) is a
        // real life change: without this it was dropped by the early return
        // below (no StateUpdate, snapshot or World::online mirror).
        || partner_life_changed;
    if !changed {
        if player.entity_state == EntityState::Sit && !player.dead {
            // A world job (stage 3a-5, `session::world_job`).
            let job_result = world_job::on_world(world, |job_world| {
                let world = &mut *job_world;
                {
                    if let Some(map) = world.maps.get_mut(&player.map) {
                        map.recover_standing_owned_entities(&player.name);
                    }
                }
            })
            .await;
            job_result
        }
        if item_use_ready {
            complete_pending_item_use(account, revision, player, world, writer, map_rx, visibility)
                .await?;
        }
        if resource_action_ready {
            {
                let mut job_out = Out::new();
                let result = world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        let writer = &mut job_out;
                        complete_pending_resource_action_in(
                            account,
                            revision,
                            player,
                            job_world,
                            storage_url,
                            writer,
                        )
                    })
                })
                .await;
                writer.append(&mut job_out);
                result
            }?;
        }
        return Ok(());
    }

    // The source accumulates online time every second but saves on its normal
    // character-save cadence. Ignore this clock alone when deciding whether
    // the effect tick needs an immediate storage revision; logout and any real
    // durable mutation still persist the current value.
    let mut durable_comparison = player.clone();
    durable_comparison.online_time_secs = before.online_time_secs;
    let after_durable = match serde_json::to_vec(&durable_comparison) {
        Ok(after) => after,
        Err(error) => {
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
        world
            .lease()
            .await
            .snapshot_player_nonblocking(account, revision, player);
    }

    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            let observer_changed = crate::world::player_view(&before, &world.data)
                != crate::world::player_view(player, &world.data);
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            if pet_recovery_changed || spring_changed {
                world.sync_owned_pet(player);
            } else if let Some((before_life, after_life)) = divine_regen {
                // In place keeps the pet's route, timers and effects; if the
                // runtime life no longer matches, rebuild it from the durable
                // item so the two never drift apart.
                let applied = world.maps.get_mut(&player.map).is_some_and(|map| {
                    map.set_owned_pet_life(&player.name, before_life, after_life)
                });
                if !applied {
                    world.sync_owned_pet(player);
                }
            }
            let team_update = world.sync_party_player_projection(player);
            if player.entity_state == EntityState::Sit && !player.dead {
                if let Some(map) = world.maps.get_mut(&player.map) {
                    map.recover_standing_owned_entities(&player.name);
                }
            }
            // Nearby and party life bars expose both the current pool and the
            // derived maximum. An effect can therefore require a public refresh
            // even when no recovery point was consumed on this tick.
            if observer_changed || team_update.is_some() {
                if let Some(map) = world.maps.get(&player.map) {
                    if observer_changed {
                        map.broadcast(S2cMsg::NpcChanged {
                            npc: crate::world::player_view(player, &world.data),
                        });
                    }
                }
                if let Some(team_update) = team_update {
                    publish_private_team_message(&world, "", &team_update);
                }
            }
        })
    })
    .await;

    if task_state_changed {
        writer.push(Outgoing::Message(task_snapshot(player, world).await));
    }
    if daily_reset.reset {
        writer.push(Outgoing::Message(S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: xlqy3_shared::tr!("每日任务已经重置").into(),
        }));
    }

    if flag_outcome.leveled_up {
        writer.push(Outgoing::Message(S2cMsg::LevelUp {
            level: player.level,
            base_pts: player.base_pts,
        }));
        let level_effect = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                crate::session::level_effect::publish_player_level_effect_in(player, job_world)
            })
        })
        .await;
        writer.push(Outgoing::Message(level_effect));
    }
    if flag_outcome.attributes_changed {
        writer.push(Outgoing::Message(attr_update(player, world).await));
    }

    if before_resources != (player.life, player.thew, player.mana, player.dander)
        || before.effects != player.effects
        || flag_outcome.exp_added != 0
        || flag_outcome.numen_added != 0
        || flag_outcome.attributes_changed
    {
        writer.push(Outgoing::Message(state_update(player, world).await));
    }
    if before_skills
        .iter()
        .map(|skill| skill.cooldown_ticks)
        .ne(player.skills.iter().map(|skill| skill.cooldown_ticks))
    {
        writer.push(Outgoing::Message(S2cMsg::SkillList {
            skills: player.skills.clone().into_inner(),
            quick_skill_ids: player.quick_skill_ids.to_vec(),
        }));
    }
    if effect_inventory_changed || pet_recovery_changed || divine_regen_in_bag {
        writer.push(Outgoing::Message(inventory_update(player)));
    }
    match vending_fee {
        crate::vending::FeeOutcome::Charged(_) => {
            writer.push(Outgoing::Message(inventory_update(player)));
        }
        crate::vending::FeeOutcome::Stopped => {
            writer.push(Outgoing::Message(vending_result(
                player,
                VendingCommand::Stop,
                true,
                "insufficient-stall-fee",
                &crate::world::player_entity_id(&player.name),
                0,
                "",
                0,
                0,
                0,
            )));
            writer.push(Outgoing::Message(state_update(player, world).await));
            // A world job (stage 3a-5, `session::world_job`).
            let job_result = world_job::on_world(world, |job_world| {
                let world = &mut *job_world;
                {
                    if let Some(map) = world.maps.get(&player.map) {
                        map.broadcast(S2cMsg::NpcChanged {
                            npc: crate::world::player_view(player, &world.data),
                        });
                    }
                }
            })
            .await;
            job_result
        }
        crate::vending::FeeOutcome::None | crate::vending::FeeOutcome::LicenseExempt => {}
    }
    if let Some((mut outcome, remaining)) = craft_outcome {
        if let Some(item) = outcome.floor_output.take() {
            // A world job (stage 3a-5, `session::world_job`).
            let job_result = world_job::on_world(world, |job_world| {
                let world = &mut *job_world;
                {
                    if let Some(map) = world.maps.get_mut(&player.map) {
                        let mut rng = rand::thread_rng();
                        let x = (i32::from(player.x) + rand::Rng::gen_range(&mut rng, -32..=32))
                            .clamp(0, i32::from(u16::MAX)) as u16;
                        let y = (i32::from(player.y) + rand::Rng::gen_range(&mut rng, -16..=16))
                            .clamp(0, i32::from(u16::MAX)) as u16;
                        let id = map.drop_item_with_rng(item, x, y, player.name.clone(), &mut rng);
                        let view = map
                            .floor_items
                            .iter()
                            .rev()
                            .find(|floor| floor.id == id)
                            .map(crate::world::floor_item_view)
                            .expect("new medicine floor item");
                        map.broadcast(S2cMsg::FloorItem {
                            item: view,
                            appeared: true,
                        });
                    } else {
                        outcome.ok = false;
                        outcome.reason = "map-not-loaded".to_string();
                    }
                }
            })
            .await;
            job_result
        }
        let operation = CraftOperation::from_u8(outcome.action)
            .map(CraftOperation::source_name)
            .unwrap_or_default()
            .to_string();
        writer.push(Outgoing::Message(S2cMsg::CraftResult {
            phase: if remaining > 0 {
                CraftPhase::Pending
            } else {
                CraftPhase::Completed
            },
            ok: outcome.ok,
            action: outcome.action,
            operation,
            recipe: outcome.recipe,
            output: outcome.output,
            quantity: outcome.quantity,
            consumed: outcome.consumed,
            reason: outcome.reason,
            delay_seconds: if remaining > 0 {
                crate::crafting::SOURCE_CRAFT_DELAY_SECONDS
            } else {
                0
            },
            gold: player.gold,
            numen: player.numen,
            skill_name: outcome.skill_name,
            skill_level: outcome.skill_level,
            skill_exp: outcome.skill_exp,
            remaining,
        }));
        writer.push(Outgoing::Message(S2cMsg::Inventory {
            inv: player.inventory.clone(),
            gold: player.gold,
            store_gold: player.store_gold,
            item_gold: player.item_gold,
            cloth_appearance: player.cloth_appearance,
            weapon_appearance: player.weapon_appearance,
        }));
        if before_skills != player.skills {
            writer.push(Outgoing::Message(S2cMsg::SkillList {
                skills: player.skills.clone().into_inner(),
                quick_skill_ids: player.quick_skill_ids.to_vec(),
            }));
        }
    }
    if item_use_ready {
        complete_pending_item_use(account, revision, player, world, writer, map_rx, visibility)
            .await?;
    }
    if resource_action_ready {
        {
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    let writer = &mut job_out;
                    complete_pending_resource_action_in(
                        account,
                        revision,
                        player,
                        job_world,
                        storage_url,
                        writer,
                    )
                })
            })
            .await;
            writer.append(&mut job_out);
            result
        }?;
    }
    Ok(())
}

