use super::publication::DeferredDropRoll;
use super::rules::{source_drop_task_vars, source_team_activity_exp};
use super::*;

pub(super) struct NpcKillContext<'a> {
    pub(super) target_id: &'a str,
    pub(super) actor_pet_before: Option<xlqy3_shared::models::ItemSlot>,
    pub(super) damage: i32,
    pub(super) npc_name: String,
    pub(super) target_x: u16,
    pub(super) target_y: u16,
    pub(super) npc_before: NpcInstance,
    pub(super) death_script: String,
    pub(super) kill_snapshot: KillSnapshot,
    pub(super) is_pet_hit: bool,
    pub(super) action_result: S2cMsg,
    pub(super) wear_events: Vec<S2cMsg>,
    pub(super) public_events: Vec<S2cMsg>,
}

pub(super) async fn settle_npc_kill(
    ctx: NpcKillContext<'_>,
    player: &mut PlayerState,
    world: &SharedWorld,
    rng: &mut rand::rngs::SmallRng,
) -> Result<Option<AttackResult>> {
    let NpcKillContext {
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
        mut public_events,
    } = ctx;
    let has_death_script = !death_script.trim().is_empty();
    let actor_level_before = player.level;

    // NPC killed. `NpcBeKilled` rewards every live, same-map contributor,
    // while loot/death-script ownership belongs to every contributor tied for
    // the highest accumulated applied damage. Keep those two decisions
    // separate; the last hit has no special authority.
    let (
        mut rewards,
        deferred_drop_rolls,
        changed,
        actor_after,
        source_script_before,
        mut source_outcome,
        v3_actor_notices,
        v3_actor_inv_changed,
    ) = {
        let mut w = world.lease().await;
        let source_team_exp_limit = w.source_team_exp_limit;
        let KillSnapshot {
            exp_reward,
            npc_level,
            drop_table,
            min_drop_count,
            max_drop_count,
            npc_class,
            npc_type,
            contributions,
            changed,
        } = kill_snapshot;
        let activity_exp = source_team_activity_exp(
            exp_reward,
            npc_class,
            npc_type,
            contributions.len(),
            source_team_exp_limit,
        );
        let mut same_map_players: HashMap<String, PlayerState> = w
            .online
            .iter()
            .filter(|(_, state)| state.map == player.map)
            .map(|(name, state)| (name.clone(), state.clone()))
            .collect();
        same_map_players.insert(player.name.clone(), player.clone());
        let eligible_players: HashMap<String, PlayerState> = same_map_players
            .iter()
            .filter(|(_, state)| !state.dead)
            .map(|(name, state)| (name.clone(), state.clone()))
            .collect();
        let eligible_state = |name: &str| eligible_players.get(name).cloned();

        let policy = crate::v3_config::current().policy_for_map(&player.map);
        let no_numen_from = policy.no_numen_from_level;
        let second_numen = w.couples.second_numen_per_kill;

        let mut rewards: HashMap<String, crate::world::CombatReward> = HashMap::new();
        let highest_damage = contributions
            .iter()
            .map(|contribution| contribution.damage)
            .max()
            .unwrap_or(0);
        for contribution in &contributions {
            let Some(contributor) = eligible_state(&contribution.player_name) else {
                continue;
            };
            let level_gap = i32::from(contributor.level) - i32::from(npc_level);
            let base_exp = if level_gap >= 20 { 1 } else { activity_exp };
            let party_snapshot = w.parties.find_by_member(&contributor.name).cloned();
            let active_party = party_snapshot
                .as_ref()
                .filter(|party| party.members().len() > 1);
            let relationship_exp = active_party.map_or(base_exp, |party| {
                party::source_exp_pool(base_exp, party.members().len(), party.policy.exp_mode)
            });

            // `exp` is `Some` for each source `AddSpcFightExp` call. Every
            // call raises its award to at least 1 before flags
            // (GameMain.cpp:14363-14364) and derives its own pet share
            // (14351-14359); `None` awards numen/favor/credit only.
            let mut add_reward =
                |target: &str, exp: Option<i64>, numen: i32, favor: i32, kill_credit: bool| {
                    let reward = rewards.entry(target.to_string()).or_insert_with(|| {
                        crate::world::CombatReward {
                            target_player: target.to_string(),
                            map_id: player.map.clone(),
                            npc_name: npc_name.clone(),
                            npc_class,
                            pet_exp_calls: Vec::new(),
                            exp: 0,
                            numen: 0,
                            favor: 0,
                            honor: 0,
                            kill_credit: false,
                            fetch_on_kill: false,
                            script_operations: Vec::new(),
                            script_messages: Vec::new(),
                            boss_items: Vec::new(),
                            message: String::new(),
                        }
                    });
                    if let Some(exp) = exp {
                        let exp = exp.max(1);
                        reward.pet_exp_calls.push(exp);
                        reward.exp = reward.exp.saturating_add(exp);
                    }
                    reward.numen = reward.numen.saturating_add(numen.max(0));
                    reward.favor = reward.favor.saturating_add(favor.max(0));
                    reward.kill_credit |= kill_credit;
                };

            match active_party {
                Some(party) => {
                    let shares = party::source_exp_shares(
                        base_exp,
                        party.members().len(),
                        party.policy.exp_mode,
                    );
                    match party.policy.exp_mode {
                        party::PartyExpMode::Exclusive => {
                            add_reward(&contributor.name, Some(shares.contributor), 0, 0, false);
                            for member in party
                                .members()
                                .iter()
                                .filter(|member| member.id != contributor.name)
                            {
                                if eligible_state(&member.id).is_some() {
                                    add_reward(&member.id, Some(shares.each_teammate), 0, 0, false);
                                }
                            }
                        }
                        party::PartyExpMode::Shared => {
                            for member in party.members() {
                                if eligible_state(&member.id).is_some() {
                                    add_reward(&member.id, Some(shares.each_teammate), 0, 0, false);
                                }
                            }
                        }
                    }
                }
                None => add_reward(&contributor.name, Some(base_exp), 0, 0, false),
            }
            let earns_numen = level_gap < 20 && !no_numen_from.is_some_and(|level| contributor.level >= level);
            add_reward(&contributor.name, None, i32::from(earns_numen), 0, true);

            if contribution.damage == highest_damage {
                // The selected `NpcBeKilled` maximum-damage block reuses its
                // party-boosted local `Exp` for partner/apprentice bonuses.
                // Partner membership is roster-based; actual delivery still
                // resolves the target in this map. A dead partner receives
                // favor because `AddSpcFavor` has no death gate, while fight
                // EXP/numen retain their own death rejection.
                if let Some(party) = active_party {
                    if !contributor.partner.is_empty()
                        && crate::party::XlqyPartyExt::contains(party, &contributor.partner)
                    {
                        if let Some(partner) = same_map_players.get(&contributor.partner) {
                            let partner_alive = !partner.dead;
                            add_reward(
                                &partner.name,
                                partner_alive.then(|| {
                                    relationship_exp / if contributor.married { 2 } else { 4 }
                                }),
                                i32::from(
                                    second_numen
                                        && partner_alive
                                        && level_gap < 20
                                        && !no_numen_from
                                            .is_some_and(|level| partner.level >= level),
                                ),
                                if contributor.flower == partner.flower {
                                    2
                                } else {
                                    1
                                },
                                false,
                            );
                        }
                    }
                }
                if !contributor.prentice.is_empty() {
                    if let Some(prentice) = eligible_players.get(&contributor.prentice) {
                        add_reward(&prentice.name, Some(relationship_exp / 4), 0, 0, false);
                    }
                }
            }
        }
        for contribution in contributions
            .iter()
            .filter(|contribution| contribution.damage == highest_damage)
        {
            if let Some(reward) = rewards.get_mut(&contribution.player_name) {
                reward.fetch_on_kill = true;
            }
        }
        // Fight reward flags belong to each recipient, including party-share
        // recipients. Apply them after ordinary sharing and before producing
        // remote-session operations so they are never multiplied twice.
        // Event calendar multipliers (operations, design §3.8) follow the
        // per-character flags.
        let calendar_date =
            crate::inventory::source_local_datetime_at(w.simulation_clock.unix_time_ms())
                .date_naive();
        for reward in rewards.values_mut() {
            if let Some(target) = eligible_players.get(&reward.target_player) {
                reward.exp = crate::source_flags::combat_exp(target, reward.exp);
                reward.numen = crate::source_flags::combat_numen(target, reward.numen);
                reward.exp = w.data.event_calendar.scale(
                    crate::operations::calendar::MultiplierKind::KillExp,
                    calendar_date,
                    reward.exp,
                );
                reward.numen = w
                    .data
                    .event_calendar
                    .scale(
                        crate::operations::calendar::MultiplierKind::KillNumen,
                        calendar_date,
                        i64::from(reward.numen),
                    )
                    .clamp(0, i64::from(i32::MAX)) as i32;
            }
            if let Some(target) = same_map_players.get(&reward.target_player) {
                reward.favor = crate::source_flags::favor(target, reward.favor);
            }
        }
        let mut deferred_drop_rolls = Vec::new();
        let mut script_owners = Vec::new();
        for contribution in contributions
            .iter()
            .filter(|contribution| contribution.damage == highest_damage)
        {
            let Some(contributor) = eligible_state(&contribution.player_name) else {
                continue;
            };
            deferred_drop_rolls.push(DeferredDropRoll {
                drop_section: drop_table.clone(),
                npc_name: npc_name.clone(),
                min_drop_count,
                max_drop_count,
                npc_class,
                contributor: contribution.player_name.clone(),
                task_vars: source_drop_task_vars(&contributor),
            });
            script_owners.push(contribution.player_name.clone());
        }
        // Source NpcBeKilled (GameMain.cpp:14332-14336): each top-damage
        // owner of a boss-class NPC (`m_Class > 1`) is announced with
        // `SendMsgToNear` around the NPC.
        for owner in &script_owners {
            if let Some(text) = boss_kill_notice(npc_class, &npc_name, owner) {
                w.send_system_near(&player.map, target_x, target_y, &text);
            }
        }

        // Execute against a private view of every connected player. Base
        // rewards are applied first because that is the Windows call order;
        // only the owning authenticated sessions receive the resulting remote
        // operations after the actor commits.
        let mut v3_actor_notices = Vec::new();
        let mut v3_actor_inv_changed = false;
        let v3_now_ms = w.simulation_clock.unix_time_ms();
        let mut script_players = w.online.clone();
        script_players.insert(player.name.clone(), player.clone());
        let killed = causes::kill(&w, &player.name, &npc_name, &player.map);
        if let Some(boss_id) = target_id.strip_prefix("v3_boss_") {
            let before = item_ledger::now_because(killed.clone().as_kind(Kind::WorldBoss));
            let boss_contribs: Vec<(String, u64)> = contributions
                .iter()
                .map(|c| (c.player_name.clone(), c.damage.max(1) as u64))
                .collect();
            let items_cat = std::sync::Arc::clone(&w.data);
            if let Some(settled) = w.v3.settle_live_world_boss_kill(
                boss_id,
                &npc_name,
                &boss_contribs,
                &|name| script_players.get(name).map(crate::v3_service::Wearer::from),
                &items_cat.items,
                v3_now_ms,
                &mut *rng,
            ) {
                w.send_system_near(&player.map, target_x, target_y, &settled.notice);
                if settled.owner == player.name {
                    if let Some(actor) = script_players.get_mut(&player.name) {
                        if w.v3
                            .deliver_boss_items(actor, &items_cat.items, settled.items)
                        {
                            v3_actor_inv_changed = true;
                        }
                    }
                    v3_actor_notices.push(xlqy3_shared::chat_channel::system_text(settled.notice));
                } else if !settled.items.is_empty() {
                    rewards
                        .entry(settled.owner.clone())
                        .or_insert_with(|| crate::world::CombatReward {
                            target_player: settled.owner.clone(),
                            map_id: player.map.clone(),
                            npc_name: npc_name.clone(),
                            npc_class,
                            pet_exp_calls: Vec::new(),
                            exp: 0,
                            numen: 0,
                            favor: 0,
                            honor: 0,
                            kill_credit: false,
                            fetch_on_kill: false,
                            script_operations: Vec::new(),
                            script_messages: Vec::new(),
                            boss_items: Vec::new(),
                            message: String::new(),
                        })
                        .boss_items
                        .extend(settled.items);
                }
            }
            if let Some(actor) = script_players.get_mut(&player.name) {
                w.because_no_more(actor, before);
            }
        }
        for reward in rewards.values() {
            let Some(target) = script_players.get_mut(&reward.target_player) else {
                continue;
            };
            crate::pets::apply_combat_exp_calls(target, &w.data.items, &reward.pet_exp_calls)?;
            if reward.exp > 0 {
                add_exp(target, reward.exp);
            }
            target.numen = target.numen.saturating_add(reward.numen.max(0));
            target.favor = target.favor.saturating_add(reward.favor.max(0));
            if reward.kill_credit {
                let _ = crate::task_objectives::record_kill(&reward.npc_name, target);
                if reward.target_player == player.name {
                    let items_cat = std::sync::Arc::clone(&w.data);
                    let (notice, inv_changed) = w.v3.on_live_monster_kill_notice(
                        target,
                        &items_cat.items,
                        &reward.map_id,
                        &reward.npc_name,
                        reward.npc_class,
                        v3_now_ms,
                        &mut *rng,
                    );
                    if inv_changed {
                        v3_actor_inv_changed = true;
                    }
                    if let Some(notice) = notice {
                        v3_actor_notices.push(notice);
                    }
                }
                // 活跃度: timed-event and world-boss kills.
                crate::rewards::credit_kill(
                    target,
                    w.data.goals.as_deref(),
                    &reward.npc_name,
                    crate::rewards::session::today(&w),
                    !crate::rewards::session::assistant_running(&w, &reward.target_player),
                );
                // 每日任务 kill progress (completion grants through the ledger).
                let today = crate::rewards::session::today(&w);
                if let Some(ctx) = crate::session::afk_requests::daily_context(&w, today) {
                    for completed in crate::afk::commissions::record_kill(
                        target,
                        &ctx,
                        &reward.npc_name,
                        reward.npc_class,
                        &reward.map_id,
                    ) {
                        tracing::info!(player = %reward.target_player, "{}", completed.message);
                    }
                }
                // 日志: only the actor's copy is kept; remote contributors log
                // in their own `advance_combat_reward`.
                crate::player_log::kill(target, &reward.npc_name, &reward.map_id, reward.exp);
            }
        }

        if let Some(actor) = script_players.get_mut(&player.name) {
            w.that_was(actor, killed.clone());
        }
        let source_script_before =
            has_death_script.then(|| w.source_death_scripts.snapshot_state());
        let mut source_outcome = crate::death_scripts::SourceDeathOutcome::default();
        if has_death_script {
            // `GiveItemToAll` traverses accepted links, not m_PlayerList and
            // not the broad web `online` projection. Preserve accept order;
            // pre-login links have no player name, while parked characters and
            // ownerless projections are excluded.
            let online_names = w
                .source_connection_snapshot()
                .players
                .into_iter()
                .map(|player| player.name)
                .collect::<Vec<_>>();
            // Activity death scripts use the same injected logical clock as
            // combat. This keeps production behavior unchanged while making
            // controlled test worlds exercise the real 12:00/20:00 windows
            // instead of whichever wall-clock minute the test happens to run.
            let clock = crate::death_scripts::SourceScriptClock::from_unix_ms(
                w.simulation_clock.unix_time_ms(),
            );
            // Remake rule: kills on an always-open treasure-cave map pay their
            // windowed rewards at any hour.
            let always_open_map = w.source_map_always_open(&player.map);
            let executions: Vec<(String, crate::death_scripts::SourceScriptEnvironment)> =
                script_owners
                    .into_iter()
                    .map(|owner| {
                        let party_members = w
                            .parties
                            .find_by_member(&owner)
                            .map(|party| party.present_ids())
                            .unwrap_or_default();
                        let guild = w.guilds.find_by_member(&owner);
                        let guild_name = guild.map(|guild| guild.name.clone());
                        let mut guild_members = guild
                            .map(|guild| guild.members.keys().cloned().collect::<Vec<_>>())
                            .unwrap_or_default();
                        guild_members.sort();
                        (
                            owner,
                            crate::death_scripts::SourceScriptEnvironment {
                                party_members,
                                online_names: online_names.clone(),
                                guild_name,
                                guild_members,
                                clock: Some(clock),
                                time_windows_always_open: always_open_map,
                            },
                        )
                    })
                    .collect();
            for (owner, environment) in executions {
                let outcome = {
                    let world = &mut *w;
                    let scripts = &mut world.source_death_scripts;
                    let items = &world.data.items;
                    scripts.execute(
                        &death_script,
                        &npc_name,
                        &owner,
                        &mut script_players,
                        &environment,
                        items,
                        crate::inventory::source_local_day(),
                        &mut *rng,
                    )
                };
                source_outcome.merge(outcome);
            }
        }

        for (target, operations) in &source_outcome.operations {
            if target == &player.name {
                continue;
            }
            rewards
                .entry(target.clone())
                .or_insert_with(|| crate::world::CombatReward {
                    target_player: target.clone(),
                    map_id: player.map.clone(),
                    npc_name: npc_name.clone(),
                    npc_class,
                    pet_exp_calls: Vec::new(),
                    exp: 0,
                    numen: 0,
                    favor: 0,
                    honor: 0,
                    kill_credit: false,
                    fetch_on_kill: false,
                    script_operations: Vec::new(),
                    script_messages: Vec::new(),
                    boss_items: Vec::new(),
                    message: String::new(),
                })
                .script_operations
                .extend(operations.clone());
        }
        for (target, messages) in &source_outcome.direct_messages {
            if target == &player.name {
                continue;
            }
            rewards
                .entry(target.clone())
                .or_insert_with(|| crate::world::CombatReward {
                    target_player: target.clone(),
                    map_id: player.map.clone(),
                    npc_name: npc_name.clone(),
                    npc_class,
                    pet_exp_calls: Vec::new(),
                    exp: 0,
                    numen: 0,
                    favor: 0,
                    honor: 0,
                    kill_credit: false,
                    fetch_on_kill: false,
                    script_operations: Vec::new(),
                    script_messages: Vec::new(),
                    boss_items: Vec::new(),
                    message: String::new(),
                })
                .script_messages
                .extend(messages.clone());
        }
        let mut actor_after = script_players
            .remove(&player.name)
            .unwrap_or_else(|| player.clone());
        w.that_was(&mut actor_after, killed.by_script(&death_script));
        (
            rewards,
            deferred_drop_rolls,
            changed,
            actor_after,
            source_script_before,
            source_outcome,
            v3_actor_notices,
            v3_actor_inv_changed,
        )
    };
    crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |_, player| {
            *player = actor_after;
        })
    })
    .await;
    let leveled_up = player.level != actor_level_before;
    let actor_fetch = rewards
        .get(&player.name)
        .is_some_and(|reward| reward.fetch_on_kill);
    let fetch_maxima = {
        // A world job (stage 3a, `session::world_job`).
        let job_result = crate::session::world_job::run(world, player, |job_world, job_player| {
            crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
                let world = &mut *job_world;
                crate::equipment::recalculate_player(
                    player,
                    &world.data.items,
                    crate::inventory::source_local_day(),
                );
                crate::effects::clamp_player_resources(player, &world.data.skills);
                world.data.mounts.synchronize_player(player);
                let stats = if leveled_up {
                    crate::effects::refill_player_resources_to_effective_max(
                        player,
                        &world.data.skills,
                    )
                } else {
                    crate::effects::effective_player_stats(player, &world.data.skills)
                };
                [stats.life_max, stats.thew_max, stats.mana_max]
            })
        })
        .await;
        job_result
    };
    if actor_fetch {
        crate::session::world_job::run(world, player, |job_world, job_player| {
            crate::session::world_job::with_player(job_world, job_player, |_, player| {
                crate::effects::apply_equipment_fetch_with_maxima(player, fetch_maxima);
            })
        })
        .await;
    }
    let new_level = player.level;
    rewards.remove(&player.name);

    let actor_operations = source_outcome
        .operations
        .remove(&player.name)
        .unwrap_or_default();
    let actor_messages = source_outcome
        .direct_messages
        .remove(&player.name)
        .unwrap_or_default();
    let actor_gold_before = player.gold;
    let mut direct_events: Vec<S2cMsg> = wear_events;
    direct_events.extend(
        actor_messages
            .into_iter()
            .map(crate::death_scripts::ScriptLine::into_message),
    );
    if !v3_actor_notices.is_empty() {
        direct_events.extend(v3_actor_notices);
        direct_events.push(S2cMsg::GoldUpdate {
            gold: player.gold,
            store_gold: player.store_gold,
        });
    }
    let _ = actor_gold_before;
    let actor_pet_changed = player.inventory.equip[9] != actor_pet_before;
    if actor_pet_changed {
        direct_events.push(S2cMsg::Inventory {
            inv: player.inventory.clone(),
            gold: player.gold,
            store_gold: player.store_gold,
            item_gold: player.item_gold,
            cloth_appearance: player.cloth_appearance,
            weapon_appearance: player.weapon_appearance,
        });
        let before_level = actor_pet_before.as_ref().map_or(0, |pet| pet.pet_level);
        let after_level = player.inventory.equip[9]
            .as_ref()
            .map_or(0, |pet| pet.pet_level);
        if after_level > before_level {
            public_events.push(crate::pets::level_effect_message(
                player,
                rng.gen_range(1..=5),
            ));
            direct_events.push(S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: xlqy3_shared::tr!("恭喜『{}』的宠物升到了{}级", player.name, after_level),
            });
        }
    }
    if v3_actor_inv_changed
        || actor_operations.iter().any(|operation| {
            matches!(
                operation,
                crate::death_scripts::SourcePlayerOperation::GiveItem(_)
            )
        })
    {
        direct_events.push(S2cMsg::Inventory {
            inv: player.inventory.clone(),
            gold: player.gold,
            store_gold: player.store_gold,
            item_gold: player.item_gold,
            cloth_appearance: player.cloth_appearance,
            weapon_appearance: player.weapon_appearance,
        });
    }
    if actor_operations.iter().any(|operation| {
        matches!(
            operation,
            crate::death_scripts::SourcePlayerOperation::AddFame(_)
        )
    }) {
        direct_events.push(S2cMsg::PkUpdate {
            pk: player.pk,
            honor: player.honor_v2,
            fame: player.fame,
            feud_lock_remaining_ms: if crate::social::is_feud_locked(player) {
                player.feud_lock_remaining_ms
            } else {
                0
            },
            is_red: crate::social::is_red_v2(player),
        });
    }

    public_events.push(S2cMsg::NpcChanged { npc: changed });
    // `NpcBeAttackBySpc` caps the hit at the remaining life (GameMain.cpp:
    // 4537-4539), so the applied killing damage is the life the client last
    // knew; `RecvNpcDie` shows it as the final hurt number (GameClient
    // GameMain.cpp:1513-1514).
    public_events.push(S2cMsg::NpcDied {
        id: target_id.to_string(),
        name: npc_name.clone(),
        drops: vec![],
        life_before_death: damage,
    });
    let remote_rewards = rewards
        .into_values()
        .filter(|reward| reward.target_player != player.name)
        .collect();

    Ok(Some(AttackResult {
        npc_name,
        killed: true,
        leveled_up,
        new_level,
        by_pet: is_pet_hit,
        action_result,
        direct_events,
        publication: Some(AttackPublication {
            map_id: player.map.clone(),
            target_id: target_id.to_string(),
            public_events,
            remote_rewards,
            deferred_drop_rolls,
            drop_x: target_x,
            drop_y: target_y,
            rollback_npc: Some(npc_before),
            source_script_before,
            source_world_messages: source_outcome.world_messages,
            source_spawns: source_outcome.spawns,
            source_logs: source_outcome.logs,
            source_runtime_errors: source_outcome.runtime_errors,
        }),
    }))
}

/// What the lethal hit captured from the NPC for its settlement.
#[derive(Debug)]
pub(super) struct KillSnapshot {
    pub(super) exp_reward: i64,
    pub(super) npc_level: u8,
    pub(super) drop_table: String,
    pub(super) min_drop_count: u8,
    pub(super) max_drop_count: u8,
    pub(super) npc_class: u8,
    pub(super) npc_type: u8,
    pub(super) contributions: Vec<xlqy3_shared::models::NpcContribution>,
    pub(super) changed: xlqy3_shared::models::NpcView,
}

/// Source `NpcBeKilled` state change, applied by the lethal hit itself.
pub(super) fn mark_npc_killed(npc: &mut NpcInstance) -> KillSnapshot {
    npc.hp = 0;
    npc.state = EntityState::Dead;
    npc.death_effect_cleanup_pending = !npc.target_player.is_empty();
    npc.clear_target();
    npc.relive_timer = npc.template.respawn_secs;
    KillSnapshot {
        exp_reward: npc.template.exp_reward,
        npc_level: npc.template.level,
        drop_table: npc.template.drop_table.clone(),
        min_drop_count: npc.template.min_drop_count,
        max_drop_count: npc.template.max_drop_count,
        npc_class: npc.template.source_class,
        npc_type: npc.template.source_type,
        contributions: std::mem::take(&mut npc.contributions),
        changed: crate::world::npc_view(npc),
    }
}


