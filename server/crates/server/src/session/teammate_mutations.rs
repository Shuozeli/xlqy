use super::*;

/// Adopt a currency snapshot produced by a transaction owned by another
/// player. The event carries absolute balances so multiple refunds/credits can
/// be queued without applying a stale delta twice.
pub(crate) fn advance_gold_update_event_in(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    _storage_url: &str,
    event: crate::world::GoldUpdateSessionEvent,
) -> Result<Vec<S2cMsg>> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    player.gold = event.gold;
    player.store_gold = event.store_gold;
    player.item_gold = event.item_gold;
    world_job::run_in(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            world.snapshot_player_nonblocking(account, revision, player);
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
        })
    });
    let mut messages = vec![S2cMsg::GoldUpdate {
        gold: player.gold,
        store_gold: player.store_gold,
    }];
    if !event.reason.trim().is_empty() {
        messages.push(S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: event.reason,
        });
    }
    Ok(messages)
}
pub(super) struct RemoteRecallAdvance {
    pub(super) messages: Vec<S2cMsg>,
    pub(super) session_publication: Option<SessionTeleportPublication>,
    pub(super) world_publication: Option<TeleportPublication>,
}

impl RemoteRecallAdvance {
    pub(super) fn empty() -> Self {
        Self {
            messages: Vec::new(),
            session_publication: None,
            world_publication: None,
        }
    }
}

/// One teammate's side of a remote teammate mutation, planned on its world
/// copy (stage 3a): what the teammate's owner used to prepare. `Err` with an
/// empty message is the source's silent no-op (the teammate is left out);
/// any other message rejects the actor's command.
///
/// `actor` is the one who acts as it was before its command: the world's copy
/// has the actor's own half of the change already (it is a couple, or alone
/// again), and every rule here asks about the time before.
pub(super) fn plan_teammate_mutation_in(
    world: &crate::world::World,
    player: &PlayerState,
    actor: &PlayerState,
    actor_map: String,
    party_id: String,
    mutations: Vec<crate::task_ir::TaskTeammateMutation>,
) -> std::result::Result<TeammatePlan, String> {
    let actor_name = actor.name.clone();
    if actor_name == player.name || mutations.is_empty() {
        return Err(String::new());
    }
    let party_experience_only = mutations.iter().all(|mutation| {
        matches!(
            mutation,
            crate::task_ir::TaskTeammateMutation::AddPartyExperience { .. }
        )
    });
    let global_partner_release = mutations
        .iter()
        .all(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::FreePartner));
    let global_marriage_release = mutations
        .iter()
        .all(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::FreeMarry));
    let global_relationship_release = global_partner_release || global_marriage_release;
    if !global_relationship_release
        && mutations.iter().any(|mutation| {
            matches!(
                mutation,
                crate::task_ir::TaskTeammateMutation::FreePartner
                    | crate::task_ir::TaskTeammateMutation::FreeMarry
            )
        })
    {
        return Err("global relationship release cannot share a teammate mutation batch".into());
    }

    let (eligible, actor_snapshot, mut dialogue_after) = {
        let actor_snapshot = world.online.get(&actor_name).map(|_| actor);
        let actor_party = world.parties.find_by_member(&actor_name);
        let target_party = world.parties.find_by_member(&player.name);
        let eligible = if global_partner_release {
            actor_snapshot.is_some_and(|actor| !actor.married && actor.partner == player.name)
        } else if global_marriage_release {
            actor_snapshot.is_some_and(|actor| actor.married && actor.partner == player.name)
        } else if party_experience_only {
            // Where it is now: a script may have moved it first.
            (world.online.get(&actor_name)).is_some_and(|actor| actor.map == actor_map)
                && !player.dead
                && player.map == actor_map
                && actor_party.is_some_and(|party| {
                    crate::party::XlqyPartyExt::id_string(party) == party_id
                        && party.members().iter().any(|member| member.id == actor_name)
                        && party
                            .members()
                            .iter()
                            .any(|member| member.id == player.name)
                })
                && target_party
                    .is_some_and(|party| crate::party::XlqyPartyExt::id_string(party) == party_id)
        } else {
            actor_snapshot.is_some()
                && player.map == actor_map
                && actor_party.is_some_and(|party| {
                    crate::party::XlqyPartyExt::id_string(party) == party_id
                        && party.members().len() == 2
                        && party.members().iter().any(|member| member.id == actor_name)
                        && party
                            .members()
                            .iter()
                            .any(|member| member.id == player.name)
                })
                && target_party
                    .is_some_and(|party| crate::party::XlqyPartyExt::id_string(party) == party_id)
        };
        (
            eligible,
            actor_snapshot,
            world.task_dialogues.get(&player.name).cloned(),
        )
    };
    if !eligible {
        return Err(String::new());
    }

    let mut target = player.clone();
    let mut added_tasks = Vec::new();
    let mut accepted_any = false;
    let mut publish_task_snapshot = false;
    let mut publish_direct_state = false;
    let mut publish_player_state = false;
    let mut publish_gold = false;
    let mut publish_fame = false;
    let mut publish_inventory = false;
    let mut publish_attributes = false;
    let mut leveled_up = false;
    for mutation in &mutations {
        let result = match mutation {
            crate::task_ir::TaskTeammateMutation::SetVariable { name, value } => {
                accepted_any = true;
                publish_task_snapshot = true;
                if let Some(dialogue) = dialogue_after.as_mut() {
                    dialogue.apply_remote_client_task_variable(name, *value);
                }
                crate::task_state::set_source_var(&mut target, name, *value)
            }
            crate::task_ir::TaskTeammateMutation::AddLog { name } => {
                accepted_any = true;
                publish_task_snapshot = true;
                // As for the actor's own `AddTaskLog`: a finished task stays
                // finished, and must not end the connection of the actor.
                if crate::task_state::source_log(&target, name) == 0
                    && !crate::task_state::is_completed(&target, name)
                {
                    match crate::task_state::activate_from_source(&mut target, name, name, 0, false)
                    {
                        Ok(()) => added_tasks.push(name.clone()),
                        Err(error) => {
                            return Err(error.to_string());
                        }
                    }
                }
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::SetLog { name, value } => {
                accepted_any = true;
                publish_task_snapshot = true;
                // As for the actor's own `SetTaskLog`: the last step ends the
                // task, so the partner's 日志 lists it as finished too.
                let is_active = target.task_state.records.get(name).is_some_and(|record| {
                    record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
                });
                let finished = is_active
                    && world
                        .data
                        .task_objectives
                        .completion_steps(name)
                        .is_some_and(|completion| completion > 0 && *value >= completion);
                crate::task_state::set_source_log(&mut target, name, *value).and_then(|changed| {
                    if finished {
                        crate::task_state::complete(&mut target, name)?;
                    }
                    Ok(changed || finished)
                })
            }
            crate::task_ir::TaskTeammateMutation::DeleteLog { name } => {
                accepted_any = true;
                publish_task_snapshot = true;
                let reopened = crate::task_state::reopen(&mut target, name);
                crate::task_state::delete_source_log(&mut target, name)
                    .map(|deleted| deleted || reopened)
            }
            crate::task_ir::TaskTeammateMutation::SetPartnerBody { appearance } => {
                // Both partner hosts gate only on target->actor naming. The
                // actor's own partner string is deliberately irrelevant.
                if target.partner == actor_name {
                    target.cloth_appearance = *appearance;
                    // The source SetBody path clears m_Weapon and the complete
                    // mount identity before publishing the replacement body.
                    target.weapon_appearance = 0;
                    target.mount_id = 0;
                    target.mount_active = false;
                    crate::effects::set_own_speed(&mut target, crate::mounts::SOURCE_BASE_SPEED);
                    accepted_any = true;
                    publish_direct_state = true;
                    publish_player_state = true;
                }
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::AddPartnerFavor { value } => {
                if target.partner == actor_name {
                    let value = crate::source_flags::favor(&target, *value);
                    if value > 0 {
                        target.favor = target.favor.saturating_add(value);
                        accepted_any = true;
                        publish_direct_state = true;
                    }
                }
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::MakePartner => {
                if !actor_snapshot
                    .is_some_and(|actor| actor.partner.is_empty() && actor.gender != target.gender)
                {
                    // A required pair change rejects the complete target
                    // batch. Another accepted teammate mutation must never
                    // disguise this race and allow one-sided actor state.
                    return Err(String::new());
                }
                // The selected server checks only the actor's existing
                // partner string. It intentionally overwrites any target
                // relationship and ignores both marriage flags.
                target.partner.clone_from(&actor_name);
                target.favor = 0;
                target.couple_consent = None;
                accepted_any = true;
                publish_direct_state = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::FreePartner => {
                if target.partner == actor_name {
                    target.partner.clear();
                    target.favor = 0;
                    accepted_any = true;
                    publish_direct_state = true;
                }
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::MakeMarry => {
                if !actor_snapshot.is_some_and(|actor| {
                    !actor.married
                        && actor.partner == target.name
                        && actor.gender != target.gender
                        && target.partner == actor_name
                }) {
                    return Err(String::new());
                }
                // The Windows host deliberately does not inspect the
                // target's existing marriage flag.
                target.married = true;
                target.couple_consent = None;
                accepted_any = true;
                publish_direct_state = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::FreeMarry => {
                if target.partner == actor_name {
                    target.favor = 0;
                    target.married = false;
                    target.partner.clear();
                    accepted_any = true;
                    publish_direct_state = true;
                }
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::BecomeMaster => {
                if !actor_snapshot.is_some_and(|actor| {
                    actor.level >= 30
                        && actor.master.is_empty()
                        && actor.prentice.is_empty()
                        && target.level < 30
                        && target.master.is_empty()
                        && target.prentice.is_empty()
                }) {
                    return Err(String::new());
                }
                target.master.clone_from(&actor_name);
                target.couple_consent = None;
                accepted_any = true;
                publish_direct_state = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::ReleaseMaster => {
                if !actor_snapshot.is_some_and(|actor| actor.prentice == target.name)
                    || target.level < 30
                    || target.master != actor_name
                {
                    return Err(String::new());
                }
                target.master.clear();
                target.couple_consent = None;
                accepted_any = true;
                publish_direct_state = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::PayApprentice { reward } => reward
                .pay_apprentice(&mut target)
                .map(|paid| {
                    let leveled = paid == Some(true);
                    accepted_any = true;
                    publish_direct_state = true;
                    publish_gold = true;
                    publish_fame = true;
                    publish_attributes |= leveled;
                    publish_player_state |= leveled;
                    leveled_up |= leveled;
                    false
                }),
            crate::task_ir::TaskTeammateMutation::AddExperience { value }
            | crate::task_ir::TaskTeammateMutation::AddPartyExperience { value } => {
                let gained = i64::from(*value);
                if target.exp.checked_add(gained).is_none() {
                    Err(anyhow::anyhow!("teammate experience would overflow"))
                } else {
                    let (leveled, _) = xlqy3_shared::formulas::add_exp(&mut target, gained);
                    accepted_any = true;
                    // AddSpcExp publishes the target's EXP even when no level
                    // changes. The web protocol carries EXP in StateUpdate.
                    publish_direct_state = true;
                    publish_attributes |= leveled;
                    publish_player_state |= leveled;
                    leveled_up |= leveled;
                    Ok(false)
                }
            }
            crate::task_ir::TaskTeammateMutation::GiveGold { value } => {
                crate::gold::add_gold(&mut target.gold, i128::from(*value));
                accepted_any = true;
                // AddSpcGold always sends its currency packet, including when
                // the source clamp leaves the stored value unchanged.
                publish_gold = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::AddFame { value } => {
                target.fame = target.fame.saturating_add(*value).max(0);
                accepted_any = true;
                // AddSpcFame also publishes for a zero or clamped delta.
                publish_fame = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::ConsumeCarryItem { expected, quantity } => {
                let today = crate::inventory::source_local_day();
                target.inventory.normalize_source_item_order();
                let selected = target
                    .inventory
                    .source_ordered_bag_indices()
                    .into_iter()
                    .find(|index| {
                        target.inventory.bag[*index].as_ref().is_some_and(|item| {
                            item.source_instance_id == expected.source_instance_id
                                && item.name == expected.name
                                && item.quantity >= *quantity
                                && !crate::inventory::is_expired(item, today)
                        })
                    });
                let Some(index) = selected else {
                    return Err(String::new());
                };
                let selected = target.inventory.bag[index]
                    .as_ref()
                    .expect("located teammate carry item");
                if selected.quantity != expected.quantity
                    || selected.bound != expected.bound
                    || selected.expires_at_day != expected.expires_at_day
                    || crate::world::SourceItemAuditSnapshot::from_item(selected) != expected.audit
                {
                    return Err(String::new());
                }
                let selected = target.inventory.bag[index]
                    .as_mut()
                    .expect("validated teammate carry item");
                selected.quantity -= *quantity;
                if selected.quantity == 0 {
                    let source_instance_id = selected.source_instance_id;
                    target.inventory.bag[index] = None;
                    target
                        .inventory
                        .note_source_item_removed(source_instance_id);
                }
                accepted_any = true;
                publish_inventory = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::GrantSourceItem { item }
            | crate::task_ir::TaskTeammateMutation::GrantTaskItem { item } => {
                if let Err(error) = crate::inventory::receive_source_item_to_bag(
                    &mut target.inventory,
                    &world.data.items,
                    item.clone(),
                ) {
                    return Err(error.to_string());
                }
                accepted_any = true;
                publish_inventory = true;
                Ok(false)
            }
        };
        if let Err(error) = result {
            return Err(error.to_string());
        }
    }
    // A relationship race after the actor's immutable VM snapshot is the
    // source silent no-op. Do not advance the target row revision merely
    // because a now-ineligible intent crossed the owner channel.
    if !accepted_any {
        return Err(String::new());
    }
    if publish_attributes {
        crate::equipment::recalculate_player(
            &mut target,
            &world.data.items,
            crate::inventory::source_local_day(),
        );
        crate::effects::clamp_player_resources(&mut target, &world.data.skills);
        world.data.mounts.synchronize_player(&mut target);
    }

    Ok(TeammatePlan {
        target,
        dialogue_after,
        added_tasks,
        publish_task_snapshot,
        publish_direct_state,
        publish_player_state,
        publish_gold,
        publish_fame,
        publish_inventory,
        publish_attributes,
        leveled_up,
    })
}

/// What a planned teammate mutation changes and which updates its owner's
/// client gets once the actor's transaction commits.
pub(super) struct TeammatePlan {
    pub(super) target: PlayerState,
    pub(super) dialogue_after: Option<crate::task_ir::TaskDialogueSession>,
    pub(super) added_tasks: Vec<String>,
    pub(super) publish_task_snapshot: bool,
    pub(super) publish_direct_state: bool,
    pub(super) publish_player_state: bool,
    pub(super) publish_gold: bool,
    pub(super) publish_fame: bool,
    pub(super) publish_inventory: bool,
    pub(super) publish_attributes: bool,
    pub(super) leveled_up: bool,
}

/// Put a committed teammate plan into the world with its revision (the
/// teammate was held since the plan) and send the teammate's client its
/// updates on its message lane.
pub(super) fn apply_teammate_mutation_in(world: &mut crate::world::World, plan: TeammatePlan) {
    let name = plan.target.name.clone();
    if !world.online.contains_key(&name) {
        return;
    }
    world.online.insert(name.clone(), plan.target.clone());
    world.task_dialogues.remove(&name);
    if let Some(dialogue) = plan.dialogue_after {
        world.task_dialogues.insert(name.clone(), dialogue);
    }
    if plan.publish_task_snapshot {
        // `SetTeamVar` also reaches the teammate's client table, with or
        // without an open script: 渔翁.txt:81 reads 青炔火玉 from it.
        synchronize_source_client_variables(world, &plan.target);
    }
    let player = plan.target;
    let mut messages = plan
        .added_tasks
        .into_iter()
        .map(|task| S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: xlqy3_shared::tr!(fmt "你接到了『{task}』任务"),
        })
        .collect::<Vec<_>>();
    if plan.publish_task_snapshot {
        // One final authoritative task snapshot after the atomic commit, so
        // intermediate states never leak.
        messages.push(crate::task_state::snapshot(&player, &world.data));
    }
    if plan.publish_inventory {
        messages.push(inventory_update(&player));
    }
    if plan.publish_gold {
        messages.push(S2cMsg::GoldUpdate {
            gold: player.gold,
            store_gold: player.store_gold,
        });
    }
    if plan.publish_fame {
        messages.push(world.data.pk_rules.pk_update_msg(&player));
    }
    if plan.leveled_up {
        messages.push(S2cMsg::LevelUp {
            level: player.level,
            base_pts: player.base_pts,
        });
        messages.push(crate::session::level_effect::publish_player_level_effect_in(&player, world));
    }
    if plan.publish_attributes {
        messages.push(crate::session::projection::attr_update_with(
            &player,
            &world.data,
        ));
    }
    if plan.publish_direct_state {
        messages.push(crate::session::projection::state_update_with(
            &player,
            &world.data,
        ));
    }
    for message in messages {
        world.mailboxes.messages.post(&name, message);
    }
}

/// The world tick's hooks into session code (`world::TickHooks`).
pub(crate) fn tick_hooks() -> crate::world::TickHooks {
    crate::world::TickHooks {
        global_experience: global_experience_pass,
    }
}

pub(super) fn global_experience_pass(world: SharedWorld, value: i32) -> crate::world::TickPass {
    Box::pin(async move { commit_global_experience_to_all(&world, value).await })
}

/// The minute script's `AddExpToAll(value)` for every character a session or
/// a parked character's actor owns: one job adds the experience to all of them,
/// tells each owner on its message lane and saves the changed characters
/// together. Returns how many characters took part.
pub(crate) async fn commit_global_experience_to_all(
    world: &SharedWorld,
    value: i32,
) -> Result<usize> {
    let names = world_job::on_world(world, |world| world.source_process_players()).await?;
    world_job::on_world(world, |world| {
        add_global_experience_in(world, &names, value)
    })
    .await
}

pub(super) fn add_global_experience_in(
    world: &mut crate::world::World,
    names: &[String],
    value: i32,
) -> Result<usize> {
    let gained = i64::from(value);
    // Refused for everyone or for no one.
    for name in names {
        anyhow::ensure!(
            world
                .online
                .get(name)
                .is_none_or(|player| player.exp.checked_add(gained).is_some()),
            "global experience would overflow for '{name}'"
        );
    }
    let mut taken_part = 0;
    let mut rows = Vec::new();
    for name in names {
        let Some(before) = world.online.get(name).cloned() else {
            continue;
        };
        if !world.storage_revisions.contains_key(name) {
            tracing::warn!(character = %name, "global experience: no recorded revision; left out");
            continue;
        }
        let mut player = before.clone();
        let leveled_up = add_global_experience(world, &mut player, gained);
        world.online.insert(name.clone(), player.clone());
        taken_part += 1;
        if serde_json::to_vec(&player)? != serde_json::to_vec(&before)? {
            rows.extend(world.changed_rows(name));
        }
        // StateUpdate for every value, including zero.
        let mut messages = vec![crate::session::projection::state_update_with(
            &player,
            &world.data,
        )];
        if leveled_up {
            if let Some(map) = world.maps.get(&player.map) {
                map.broadcast(S2cMsg::NpcChanged {
                    npc: crate::world::player_view(&player, &world.data),
                });
            }
            messages.push(S2cMsg::LevelUp {
                level: player.level,
                base_pts: player.base_pts,
            });
            messages
                .push(crate::session::level_effect::publish_player_level_effect_in(&player, world));
            messages.push(crate::session::projection::attr_update_with(
                &player,
                &world.data,
            ));
        }
        for message in messages {
            world.mailboxes.messages.post(name, message);
        }
    }
    world.save_together(rows);
    Ok(taken_part)
}

/// The selected `AddSpcExp`: no EXP for positive experience at the
/// class-specific cap, but 满级经验转元神 (2026-11-19) still converts it
/// (`formulas::add_exp`); a level-up recomputes the derived stats.
pub(super) fn add_global_experience(
    world: &crate::world::World,
    player: &mut PlayerState,
    gained: i64,
) -> bool {
    let (leveled_up, _) = xlqy3_shared::formulas::add_exp(player, gained);
    if leveled_up {
        crate::equipment::recalculate_player(
            player,
            &world.data.items,
            crate::inventory::source_local_day(),
        );
        world.data.mounts.synchronize_player(player);
        crate::effects::refill_player_resources_to_effective_max(player, &world.data.skills);
        crate::effects::clamp_player_resources(player, &world.data.skills);
    }
    leveled_up
}

