use super::*;

/// Commit an EXP/numen/task-credit share produced by another contributor's
/// NPC kill. The reward is private until the target session has persisted it,
/// which prevents `World::online` from outrunning that character's CAS row.
#[cfg(test)]
pub(crate) async fn advance_combat_reward(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    reward: crate::world::CombatReward,
) -> Result<Vec<S2cMsg>> {
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            advance_combat_reward_in(account, revision, player, job_world, _storage_url, reward)
        })
    })
    .await
}

/// [`advance_combat_reward`] on the world itself (inside a world job).
pub(crate) fn advance_combat_reward_in(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    _storage_url: &str,
    reward: crate::world::CombatReward,
) -> Result<Vec<S2cMsg>> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    if reward.target_player != player.name {
        return Ok(Vec::new());
    }

    let killed = causes::kill(world, &player.name, &reward.npc_name, &reward.map_id);
    world.because(player, killed);
    let before = player.clone();
    let pet_exp_outcome = world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            crate::pets::apply_combat_exp_calls(player, &world.data.items, &reward.pet_exp_calls)
        })
    });
    let pet_exp_outcome = match pet_exp_outcome {
        Ok(outcome) => outcome,
        Err(error) => {
            restore_authenticated_player_in(player, &before, world);
            return Err(error);
        }
    };
    let (mut leveled_up, _) = if reward.exp > 0 {
        xlqy3_shared::formulas::add_exp(player, reward.exp)
    } else {
        (false, player.level)
    };
    player.numen = player.numen.saturating_add(reward.numen.max(0));
    player.favor = player.favor.saturating_add(reward.favor.max(0));
    player.honor_v2 = player.honor_v2.saturating_add(reward.honor).max(0);
    if reward.kill_credit {
        crate::task_objectives::record_kill(&reward.npc_name, player)?;
        crate::player_log::kill(player, &reward.npc_name, &reward.map_id, reward.exp);
        // 活跃度: timed-event and world-boss kills of a contributor.
        let (today, manual, data) = {
            (
                crate::rewards::session::today(&world),
                !crate::rewards::session::assistant_running(&world, &player.name),
                std::sync::Arc::clone(&world.data),
            )
        };
        crate::rewards::credit_kill(
            player,
            data.goals.as_deref(),
            &reward.npc_name,
            today,
            manual,
        );
    }
    // 每日委托: kill progress; a reached count grants its reward at once.
    let mut kill_notices: Vec<S2cMsg> = if reward.kill_credit {
        let today = crate::rewards::session::today(&world);
        afk_requests::daily_context(world, today)
            .map(|ctx| {
                crate::afk::commissions::record_kill(
                    player,
                    &ctx,
                    &reward.npc_name,
                    reward.npc_class,
                    &reward.map_id,
                )
            })
            .unwrap_or_default()
            .into_iter()
            .map(|completed| xlqy3_shared::chat_channel::system_text(completed.message))
            .collect()
    } else {
        Vec::new()
    };
    let mut v3_inv_changed = false;
    if !reward.boss_items.is_empty() {
        let items_cat = std::sync::Arc::clone(&world.data);
        if world
            .v3
            .deliver_boss_items(player, &items_cat.items, reward.boss_items)
        {
            v3_inv_changed = true;
        }
    }
    if reward.kill_credit {
        let now_ms = world.simulation_clock.unix_time_ms();
        let mut rng = rand::thread_rng();
        let items_cat = std::sync::Arc::clone(&world.data);
        let (line, inv_changed) = world.v3.on_live_monster_kill_notice(
            player,
            &items_cat.items,
            &reward.map_id,
            &reward.npc_name,
            reward.npc_class,
            now_ms,
            &mut rng,
        );
        if inv_changed {
            v3_inv_changed = true;
        }
        if let Some(line) = line {
            kill_notices.push(line);
        }
    }
    let moon_box_recheck = if reward.kill_credit {
        match run_moon_box_kill_recheck_in(player, world, &reward.npc_name) {
            Ok(advance) => advance,
            Err(error) => {
                restore_authenticated_player_in(player, &before, world);
                return Err(error);
            }
        }
    } else {
        None
    };
    let script_applied = world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            crate::death_scripts::apply_player_operations(
                player,
                &reward.script_operations,
                &world.data.items,
                crate::inventory::source_local_day(),
            )
        })
    });
    leveled_up |= script_applied.leveled_up;
    let fetch_maxima = world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            crate::equipment::recalculate_player(
                player,
                &world.data.items,
                crate::inventory::source_local_day(),
            );
            crate::effects::clamp_player_resources(player, &world.data.skills);
            world.data.mounts.synchronize_player(player);
            let stats = if leveled_up {
                crate::effects::refill_player_resources_to_effective_max(player, &world.data.skills)
            } else {
                crate::effects::effective_player_stats(player, &world.data.skills)
            };
            [stats.life_max, stats.thew_max, stats.mana_max]
        })
    });
    if reward.fetch_on_kill {
        crate::effects::apply_equipment_fetch_with_maxima(player, fetch_maxima);
    }
    let new_level = player.level;

    let pet_level_effect = (pet_exp_outcome.levels_gained > 0)
        .then(|| crate::pets::level_effect_message(player, rand::thread_rng().gen_range(1..=5)));
    world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            world.snapshot_player_nonblocking(account, revision, player);
            synchronize_source_client_variables(&mut *world, player);
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            if pet_exp_outcome.changed {
                world.sync_owned_pet(player);
            }
            if let Some(effect) = pet_level_effect.clone() {
                if let Some(map) = world.maps.get(&player.map) {
                    map.broadcast(effect);
                }
            }
            if let Some(advance) = &moon_box_recheck {
                world.publish_task_world_actions(advance.world_actions.clone());
            }
        })
    });

    // The 你得到了N经验/元神/好感 lines are client projections of the stat
    // deltas (GameClient GameMain.cpp RecvSpcExp/Numen/Favor), so the server
    // sends only a scripted reward message.
    let reward_lines = if reward.message.is_empty() {
        Vec::new()
    } else {
        vec![reward.message]
    };
    let mut messages = reward_lines
        .into_iter()
        .map(xlqy3_shared::chat_channel::system_text)
        .collect::<Vec<_>>();
    messages.extend(
        reward
            .script_messages
            .into_iter()
            .map(crate::death_scripts::ScriptLine::into_message),
    );
    if let Some(advance) = &moon_box_recheck {
        messages.extend(task_presentation_messages(&advance.effects));
        messages.extend(advance.presentation_messages.iter().cloned());
        messages.extend(
            advance
                .effects
                .system_messages
                .iter()
                .cloned()
                .map(|text| S2cMsg::Chat {
                    channel: xlqy3_shared::chat_channel::SYSTEM,
                    from: String::new(),
                    to: String::new(),
                    text,
                }),
        );
    }
    let changed_fame = reward.script_operations.iter().any(|operation| {
        matches!(
            operation,
            crate::death_scripts::SourcePlayerOperation::AddFame(_)
        )
    });
    if reward.honor != 0 || changed_fame {
        messages.push(world.data.pk_rules.pk_update_msg(player));
    }
    if leveled_up {
        messages.push(S2cMsg::LevelUp {
            level: new_level,
            base_pts: player.base_pts,
        });
        messages.push(crate::session::level_effect::publish_player_level_effect_in(player, world));
    }
    if reward.numen != 0
        || reward.script_operations.iter().any(|operation| {
            matches!(
                operation,
                crate::death_scripts::SourcePlayerOperation::AddNumen(_)
            )
        })
    {
        messages.push(attr_update_with(player, &world.data));
    }
    if pet_exp_outcome.levels_gained > 0 {
        messages.push(S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: xlqy3_shared::tr!(
                "恭喜『{}』的宠物升到了{}级",
                player.name,
                player.inventory.equip[9]
                    .as_ref()
                    .map_or(0, |pet| pet.pet_level)
            ),
        });
    }
    if v3_inv_changed
        || !script_applied.added_items.is_empty()
        || pet_exp_outcome.changed
        || moon_box_recheck
            .as_ref()
            .is_some_and(|advance| advance.effects.inventory_changed)
    {
        messages.push(S2cMsg::Inventory {
            inv: player.inventory.clone(),
            gold: player.gold,
            store_gold: player.store_gold,
            item_gold: player.item_gold,
            cloth_appearance: player.cloth_appearance,
            weapon_appearance: player.weapon_appearance,
        });
    }
    messages.push(state_update_with(player, &world.data));
    if player.task_state.transition_seq != before.task_state.transition_seq {
        messages.push(crate::task_state::snapshot(player, &world.data));
    }
    if !kill_notices.is_empty() {
        messages.push(inventory_update(player));
        messages.extend(kill_notices);
    }
    if reward.honor != 0
        || reward.exp != 0
        || reward.favor != 0
        || !reward.script_operations.is_empty()
    {
        if let Some(map) = world.maps.get(&player.map) {
            map.broadcast(S2cMsg::NpcChanged {
                npc: crate::world::player_view(player, &world.data),
            });
        }
    }
    Ok(messages)
}

/// Re-run the exact selected 月光宝盒 server task only when the fourth
/// authoritative guardian subscription becomes complete. The source client
/// never emits a second RunTask for state 3, making its intermediate box grant
/// unreachable without this server-owned completion edge.
pub(super) fn run_moon_box_kill_recheck_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    killed_npc: &str,
) -> Result<Option<crate::task_ir::DialogueAdvance>> {
    const GUARDIANS: [&str; 4] = ["守月火蟾精", "守月毒蟾蜍", "守月蓝毒蛙", "守月绿毒蛙"];
    if !GUARDIANS.contains(&killed_npc)
        || player.task_vars.get("月光宝盒") != Some(&3)
        || !player
            .task_state
            .records
            .get("月光宝盒")
            .is_some_and(|record| {
                record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
                    && record.step == 1
            })
        || !GUARDIANS
            .iter()
            .all(|name| crate::task_objectives::source_kill_count(player, name) >= 1)
    {
        return Ok(None);
    }

    let advance = world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| -> anyhow::Result<_> {
            Ok({
                let ir = world
                    .data
                    .task_ir
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?;
                let script = ir.moon_box_kill_recheck_script().ok_or_else(|| {
                    anyhow::anyhow!("hash-pinned 月光宝盒 kill recheck script is unavailable")
                })?;
                let mut dialogue = crate::task_ir::TaskDialogueSession::new_detached_script(
                    script,
                    xlqy3_shared::tr!("task-completion/月光宝盒/四守月怪").into(),
                    player,
                )?;
                dialogue.start_with_runtime(
                    player,
                    &world.data.task_objectives,
                    &world.data.items,
                    &world.data.skills,
                    ir,
                )?
            })
        })
    })?;
    anyhow::ensure!(advance.complete, "月光宝盒 kill recheck attempted to yield");
    anyhow::ensure!(
        advance
            .world_actions
            .iter()
            .all(|action| matches!(action, crate::task_ir::TaskWorldAction::ActorEffect(_)))
            && advance.database_actions.is_empty(),
        "月光宝盒 kill recheck escaped its player-local capability"
    );
    anyhow::ensure!(
        player.task_vars.get("月光宝盒") == Some(&4)
            && player
                .task_state
                .records
                .get("月光宝盒")
                .is_some_and(|record| {
                    record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
                        && record.step == 2
                }),
        "月光宝盒 kill recheck did not reach the source box-grant state"
    );
    Ok(Some(advance))
}

pub(super) fn moon_box_recheck_public_messages(advance: &crate::task_ir::DialogueAdvance) -> Vec<S2cMsg> {
    advance
        .world_actions
        .iter()
        .filter_map(|action| match action {
            crate::task_ir::TaskWorldAction::ActorEffect(effect) => Some(effect.message()),
            _ => None,
        })
        .collect()
}

pub(super) fn moon_box_recheck_direct_messages(
    player: &PlayerState,
    data: &crate::world::GameData,
    advance: &crate::task_ir::DialogueAdvance,
) -> Vec<S2cMsg> {
    let mut messages = task_presentation_messages(&advance.effects);
    messages.extend(advance.presentation_messages.iter().cloned());
    messages.extend(
        advance
            .effects
            .system_messages
            .iter()
            .cloned()
            .map(|text| S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text,
            }),
    );
    if advance.effects.inventory_changed {
        messages.push(inventory_update(player));
    }
    messages.push(crate::task_state::snapshot(player, data));
    messages
}

