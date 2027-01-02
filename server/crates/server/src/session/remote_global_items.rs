use super::*;

/// `actor` as it was before its command, see [`plan_teammate_mutation_in`].
pub(super) async fn prepare_remote_teammate_mutation_intents(
    actor: &PlayerState,
    world: &SharedWorld,
    intents: Vec<crate::task_ir::TaskRemoteTeammateMutationIntent>,
) -> Result<Vec<PreparedRemoteTeammateMutation>> {
    let mut batches = Vec::<RemoteTeammateMutationBatch>::new();
    for intent in intents {
        if intent.target_name == actor.name {
            continue;
        }
        if let Some(batch) = batches
            .iter_mut()
            .find(|batch| batch.target_name == intent.target_name)
        {
            anyhow::ensure!(
                batch.actor_map == intent.actor_map && batch.party_id == intent.party_id,
                "one teammate mutation advance resolved conflicting target contexts"
            );
            batch.mutations.push(intent.mutation);
        } else {
            batches.push(RemoteTeammateMutationBatch {
                target_name: intent.target_name,
                actor_map: intent.actor_map,
                party_id: intent.party_id,
                mutations: vec![intent.mutation],
            });
        }
    }

    let mut prepared = Vec::with_capacity(batches.len());
    for batch in batches {
        let global_partner_release = batch
            .mutations
            .iter()
            .all(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::FreePartner));
        let global_marriage_release = batch
            .mutations
            .iter()
            .all(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::FreeMarry));
        let global_relationship_release = global_partner_release || global_marriage_release;
        anyhow::ensure!(
            global_relationship_release
                || !batch.mutations.iter().any(|mutation| matches!(
                    mutation,
                    crate::task_ir::TaskTeammateMutation::FreePartner
                        | crate::task_ir::TaskTeammateMutation::FreeMarry
                )),
            "global relationship release cannot share a teammate mutation batch"
        );
        let expected_partner_appearance = batch.mutations.iter().rev().find_map(|mutation| {
            if let crate::task_ir::TaskTeammateMutation::SetPartnerBody { appearance } = mutation {
                Some(*appearance)
            } else {
                None
            }
        });
        let adds_experience = batch.mutations.iter().any(|mutation| {
            matches!(
                mutation,
                crate::task_ir::TaskTeammateMutation::AddExperience { .. }
                    | crate::task_ir::TaskTeammateMutation::PayApprentice { .. }
                    | crate::task_ir::TaskTeammateMutation::AddPartyExperience { .. }
            )
        });
        let changes_inventory = batch.mutations.iter().any(|mutation| {
            matches!(
                mutation,
                crate::task_ir::TaskTeammateMutation::ConsumeCarryItem { .. }
                    | crate::task_ir::TaskTeammateMutation::GrantSourceItem { .. }
                    | crate::task_ir::TaskTeammateMutation::GrantTaskItem { .. }
            )
        });
        let makes_partner = batch
            .mutations
            .iter()
            .any(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::MakePartner));
        let frees_partner = batch
            .mutations
            .iter()
            .any(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::FreePartner));
        let makes_marriage = batch
            .mutations
            .iter()
            .any(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::MakeMarry));
        let frees_marriage = batch
            .mutations
            .iter()
            .any(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::FreeMarry));
        let becomes_master = batch
            .mutations
            .iter()
            .any(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::BecomeMaster));
        let releases_master = batch.mutations.iter().any(|mutation| {
            matches!(
                mutation,
                crate::task_ir::TaskTeammateMutation::ReleaseMaster
            )
        });
        let actor_map = batch.actor_map.clone();
        let target_name = batch.target_name.clone();
        let planned = world_job::on_world(world, |world| {
            let player = world.online.get(&batch.target_name)?.clone();
            world.mailboxes.remote_recall.address(&batch.target_name)?;
            world.process_player_account(&batch.target_name)?;
            world.storage_revisions.get(&batch.target_name)?;
            Some(plan_teammate_mutation_in(
                world,
                &player,
                actor,
                batch.actor_map,
                batch.party_id,
                batch.mutations,
            ))
        })
        .await;
        let Some(plan) = planned else {
            continue;
        };
        let plan = match plan {
            Ok(plan) => plan,
            Err(message) if message.is_empty() => continue,
            Err(message) => {
                reject_remote_teammate_mutation_proposals(prepared);
                anyhow::bail!("remote teammate mutation rejected: {message}");
            }
        };
        let valid = plan.target.name == target_name
            && (global_relationship_release || plan.target.map == actor_map)
            && (!makes_partner || (plan.target.partner == actor.name && plan.target.favor == 0))
            && (!frees_partner || (plan.target.partner.is_empty() && plan.target.favor == 0))
            && (!makes_marriage || (plan.target.married && plan.target.partner == actor.name))
            && (!frees_marriage
                || (!plan.target.married
                    && plan.target.partner.is_empty()
                    && plan.target.favor == 0))
            && (!becomes_master || plan.target.master == actor.name)
            && (!releases_master || plan.target.master.is_empty())
            && (expected_partner_appearance.is_none()
                || expected_partner_appearance.is_some_and(|appearance| {
                    plan.target.partner == actor.name
                        && plan.target.cloth_appearance == appearance
                        && plan.target.weapon_appearance == 0
                        && plan.target.mount_id == 0
                        && !plan.target.mount_active
                        && plan.target.speed == crate::mounts::SOURCE_BASE_SPEED
                }))
            && plan.publish_inventory == changes_inventory
            && (!plan.publish_player_state
                || expected_partner_appearance.is_some()
                || adds_experience);
        if !valid {
            reject_remote_teammate_mutation_proposals(prepared);
            anyhow::bail!("remote teammate mutation returned an invalid owner proposal");
        }
        prepared.push(PreparedRemoteTeammateMutation { plan });
    }
    Ok(prepared)
}

/// Nothing was asked of the teammates: dropping the plans (and their holds)
/// is the rejection.
pub(super) fn reject_remote_teammate_mutation_proposals(prepared: Vec<PreparedRemoteTeammateMutation>) {
    drop(prepared);
}

pub(super) async fn commit_remote_teammate_mutation_proposals(
    world: &SharedWorld,
    account: &str,
    revision: &mut i64,
    player: &PlayerState,
    actor_changed: bool,
    prepared: Vec<PreparedRemoteTeammateMutation>,
) -> Vec<RemoteTeammatePlayerPublication> {
    world_job::on_world(world, |world| {
        let mut rows = Vec::with_capacity(prepared.len() + 1);
        if actor_changed {
            rows.push(world.rows_to_save(account, revision, player));
        }
        let mut publications = Vec::new();
        for PreparedRemoteTeammateMutation { plan, .. } in prepared {
            if plan.publish_player_state {
                publications.push(RemoteTeammatePlayerPublication {
                    player: plan.target.clone(),
                });
            }
            let name = plan.target.name.clone();
            apply_teammate_mutation_in(world, plan);
            rows.extend(world.changed_rows(&name));
        }
        world.save_together(rows);
        publications
    })
    .await
}

pub(super) async fn prepare_remote_client_team_variable_intents(
    actor: &PlayerState,
    world: &SharedWorld,
    intents: Vec<crate::task_ir::TaskRemoteClientTeamVariableIntent>,
) -> Result<Vec<PreparedRemoteClientTeamVariable>> {
    let mut batches = Vec::<RemoteClientTeamVariableBatch>::new();
    for intent in intents {
        if intent.target_name == actor.name {
            continue;
        }
        if let Some(batch) = batches
            .iter_mut()
            .find(|batch| batch.target_name == intent.target_name)
        {
            anyhow::ensure!(
                batch.actor_map == intent.actor_map && batch.party_id == intent.party_id,
                "one client team-variable advance resolved conflicting target contexts"
            );
            batch.variables.push((intent.name, intent.value));
        } else {
            batches.push(RemoteClientTeamVariableBatch {
                target_name: intent.target_name,
                actor_map: intent.actor_map,
                party_id: intent.party_id,
                variables: vec![(intent.name, intent.value)],
            });
        }
    }

    // The source checks the teammate where it stands: both are online,
    // the teammate is on the actor's map and they are the two members of
    // the same team.
    let prepared = world_job::on_world(world, |world| {
        batches
            .into_iter()
            .filter_map(|batch| {
                let target = world.online.get(&batch.target_name)?;
                let target_account = world.owners.linked.get(&batch.target_name)?.account.clone();
                let in_pair = |party: &crate::party::Party| {
                    crate::party::XlqyPartyExt::id_string(party) == batch.party_id
                        && party.members().len() == 2
                        && party.members().iter().any(|member| member.id == actor.name)
                        && party
                            .members()
                            .iter()
                            .any(|member| member.id == batch.target_name)
                };
                let eligible = world.online.contains_key(&actor.name)
                    && target.map == batch.actor_map
                    && world
                        .parties
                        .find_by_member(&actor.name)
                        .is_some_and(in_pair)
                    && world
                        .parties
                        .find_by_member(&batch.target_name)
                        .is_some_and(|party| {
                            crate::party::XlqyPartyExt::id_string(party) == batch.party_id
                        })
                    && world
                        .client_script_variables
                        .contains_key(&batch.target_name);
                eligible.then_some(PreparedRemoteClientTeamVariable {
                    target_name: batch.target_name,
                    target_account,
                    variables: batch.variables,
                })
            })
            .collect::<Vec<_>>()
    })
    .await;
    Ok(prepared)
}

/// Nothing was asked of the teammates: dropping the plan is the rejection.
pub(super) fn reject_remote_client_team_variable_proposals(prepared: Vec<PreparedRemoteClientTeamVariable>) {
    drop(prepared);
}

/// Set the teammates' client team variables (and their open dialogue's
/// copy) on their current state; a teammate who left meanwhile is skipped.
pub(super) fn apply_remote_client_team_variables_in(
    world: &mut crate::world::World,
    prepared: Vec<PreparedRemoteClientTeamVariable>,
) {
    for prepared in prepared {
        let still_owned = world
            .owners
            .linked
            .get(&prepared.target_name)
            .is_some_and(|session| session.account == prepared.target_account)
            && world.online.contains_key(&prepared.target_name);
        if !still_owned {
            continue;
        }
        let Some(variables) = world.client_script_variables.get_mut(&prepared.target_name) else {
            continue;
        };
        for (name, value) in &prepared.variables {
            variables.insert(name.clone(), i64::from(*value));
        }
        if let Some(dialogue) = world.task_dialogues.get_mut(&prepared.target_name) {
            for (name, value) in &prepared.variables {
                dialogue.apply_remote_client_task_variable(name, *value);
            }
        }
    }
}

pub(super) async fn commit_remote_client_team_variable_proposals(
    world: &SharedWorld,
    account: &str,
    revision: &mut i64,
    player: &PlayerState,
    actor_changed: bool,
    prepared: Vec<PreparedRemoteClientTeamVariable>,
) {
    world_job::on_world(world, |world| {
        if actor_changed && !prepared.is_empty() {
            world.snapshot_player_nonblocking(account, revision, player);
            world.answer_after_saves(std::slice::from_ref(&player.name));
        }
        apply_remote_client_team_variables_in(world, prepared);
    })
    .await;
}

pub(super) async fn prepare_global_item_intents(
    actor: &PlayerState,
    world: &SharedWorld,
    intents: &[crate::task_ir::TaskGlobalItemIntent],
) -> Result<Vec<PreparedGlobalItem>> {
    // Every authenticated command shares the same finalizer, but only a
    // GiveItemToAll advance may require the accepted-connection owner set.
    // Avoid imposing that cross-owner invariant on unrelated local commands.
    if intents.is_empty() {
        return Ok(Vec::new());
    }

    #[derive(Debug)]
    struct Batch {
        target_name: String,
        expected_account: String,
        owner_scope: crate::task_ir::TaskGlobalItemOwnerScope,
        expected_connected: bool,
        operations: Vec<crate::task_ir::TaskGlobalItemOperation>,
        positions: Vec<(usize, usize)>,
    }

    let mut batches = Vec::<Batch>::new();
    {
        let mut world = world.lease().await;
        for (intent_index, intent) in intents.iter().enumerate() {
            anyhow::ensure!(
                intent.actor_name == actor.name,
                "global item intent actor changed inside one authenticated command"
            );
            let owners = match &intent.owner_scope {
                crate::task_ir::TaskGlobalItemOwnerScope::AcceptedConnections => world
                    .source_connected_player_owners()?
                    .into_iter()
                    .map(|owner| (owner.name, owner.account, true))
                    .collect::<Vec<_>>(),
                crate::task_ir::TaskGlobalItemOwnerScope::MapPlayers { map_id } => world
                    .source_map_player_owners(map_id)?
                    .into_iter()
                    .map(|owner| (owner.name, owner.account, owner.connected))
                    .collect::<Vec<_>>(),
            };
            let mut seen = HashSet::new();
            for (recipient_index, recipient) in intent.recipients.iter().enumerate() {
                anyhow::ensure!(
                    seen.insert(&recipient.name),
                    "global item intent repeats source recipient '{}'",
                    recipient.name
                );
                if recipient.name == actor.name {
                    continue;
                }
                let owner = owners
                    .iter()
                    .find(|(name, _, _)| name == &recipient.name)
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "global item recipient '{}' left before transaction prepare",
                            recipient.name
                        )
                    })?;
                anyhow::ensure!(
                    owner.2 == recipient.connected,
                    "global item recipient '{}' connection state changed",
                    recipient.name
                );
                let operation = crate::task_ir::TaskGlobalItemOperation {
                    grant: recipient.receive.then(|| intent.grant.clone()),
                    full_message: (!recipient.receive)
                        .then(|| xlqy3_shared::tr!("物品栏已满").to_string()),
                };
                if let Some(batch) = batches
                    .iter_mut()
                    .find(|batch| batch.target_name == recipient.name)
                {
                    anyhow::ensure!(
                        batch.expected_account == owner.1
                            && batch.owner_scope == intent.owner_scope
                            && batch.expected_connected == recipient.connected,
                        "global item recipient ownership changed during one transaction"
                    );
                    batch.operations.push(operation);
                    batch.positions.push((intent_index, recipient_index));
                } else {
                    batches.push(Batch {
                        target_name: recipient.name.clone(),
                        expected_account: owner.1.clone(),
                        owner_scope: intent.owner_scope.clone(),
                        expected_connected: recipient.connected,
                        operations: vec![operation],
                        positions: vec![(intent_index, recipient_index)],
                    });
                }
            }
        }
    }

    if batches.is_empty() {
        return Ok(Vec::new());
    }
    // This command is one turn, so the grants planned here land exactly as
    // written.
    world_job::on_world(world, |world| {
        batches
            .into_iter()
            .map(|batch| {
                plan_global_item_in(
                    world,
                    &batch.target_name,
                    &batch.expected_account,
                    &batch.owner_scope,
                    batch.expected_connected,
                    batch.operations,
                    batch.positions,
                )
            })
            .collect::<Result<Vec<_>>>()
    })
    .await
}

pub(super) fn global_item_audit_actions(
    intents: &[crate::task_ir::TaskGlobalItemIntent],
    prepared: &[PreparedGlobalItem],
) -> Result<Vec<crate::task_ir::TaskWorldAction>> {
    let mut actions = Vec::new();
    for (intent_index, intent) in intents.iter().enumerate() {
        for (recipient_index, recipient) in intent.recipients.iter().enumerate() {
            if !recipient.receive {
                continue;
            }
            let audit = if recipient.name == intent.actor_name {
                intent.actor_audit.clone()
            } else {
                let batch = prepared
                    .iter()
                    .find(|batch| batch.target.name == recipient.name)
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "prepared global item recipient '{}' is missing",
                            recipient.name
                        )
                    })?;
                let grant_index = batch
                    .positions
                    .iter()
                    .position(|position| *position == (intent_index, recipient_index))
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "prepared global item audit position is missing for '{}'",
                            recipient.name
                        )
                    })?;
                batch.audits[grant_index].clone()
            };
            if let Some(audit) = audit {
                actions.push(crate::task_ir::TaskWorldAction::AuditLog {
                    category: audit.category,
                    actor: audit.actor,
                    text: audit.text,
                });
            }
        }
    }
    Ok(actions)
}

/// Plan one recipient's operations on its world copy: what its owner used to
/// prepare. An error rejects the whole command, as the owner's refusal did.
#[allow(clippy::too_many_arguments)]
pub(super) fn plan_global_item_in(
    world: &mut crate::world::World,
    name: &str,
    expected_account: &str,
    owner_scope: &crate::task_ir::TaskGlobalItemOwnerScope,
    expected_connected: bool,
    operations: Vec<crate::task_ir::TaskGlobalItemOperation>,
    positions: Vec<(usize, usize)>,
) -> Result<PreparedGlobalItem> {
    let rejected = |message: &str| {
        anyhow::anyhow!("global item owner '{name}' rejected the transaction: {message}")
    };
    anyhow::ensure!(
        !operations.is_empty(),
        rejected("global item request has no operations")
    );
    let current_connected = match owner_scope {
        crate::task_ir::TaskGlobalItemOwnerScope::AcceptedConnections => world
            .source_connected_player_owners()?
            .iter()
            .find(|owner| owner.name == name && owner.account == expected_account)
            .map(|_| true),
        crate::task_ir::TaskGlobalItemOwnerScope::MapPlayers { map_id } => world
            .source_map_player_owners(map_id)?
            .iter()
            .find(|owner| owner.name == name && owner.account == expected_account)
            .map(|owner| owner.connected),
    };
    let Some(current_connected) = current_connected else {
        return Err(rejected("global item target left its source population"));
    };
    anyhow::ensure!(
        current_connected == expected_connected,
        rejected("global item target connection state changed during transaction")
    );
    let (Some(current), true) = (
        world.online.get(name),
        world.storage_revisions.contains_key(name),
    ) else {
        anyhow::bail!("global item owner response closed for '{name}'");
    };
    let mut target = current.clone();
    let mut audits = Vec::with_capacity(operations.len());
    let mut post_commit_messages = Vec::new();
    let mut save_required = false;
    for operation in operations {
        match (operation.grant, operation.full_message) {
            (Some(grant), None) => {
                save_required = true;
                let mut item = world
                    .data
                    .items
                    .new_source_slot(&grant.name, grant.quantity)
                    .map_err(|error| {
                        rejected(&format!(
                            "global item '{}' could not be created: {error}",
                            grant.name
                        ))
                    })?;
                item.bound = grant.bound;
                item.cash_shop = grant.cash_shop;
                item.expires_at_day = if item.kind == 8 {
                    0
                } else {
                    grant.expires_at_day
                };
                audits.push(crate::task_ir::source_item_audit_from_slot(
                    xlqy3_shared::tr!("任务奖励"),
                    name,
                    &item,
                ));
                let receipt = if expected_connected {
                    crate::inventory::receive_source_item(
                        &mut target.inventory,
                        &world.data.items,
                        item,
                    )
                    .map(|_| ())
                } else {
                    crate::inventory::queue_source_pick_item(
                        &mut target.inventory,
                        &world.data.items,
                        item,
                    )
                };
                receipt.map_err(|error| {
                    rejected(&format!(
                        "global item receipt rejected for '{name}': {error}"
                    ))
                })?;
            }
            (None, Some(message)) => {
                audits.push(None);
                if expected_connected {
                    post_commit_messages.push(message);
                }
            }
            _ => {
                return Err(rejected(
                    "global item operation must grant or report a full carry list",
                ))
            }
        }
    }
    Ok(PreparedGlobalItem {
        target,
        save_required,
        audits,
        post_commit_messages,
        positions,
    })
}

/// Nothing was asked of the recipients: dropping the plans
/// is the rejection.
pub(super) fn reject_global_item_proposals(prepared: Vec<PreparedGlobalItem>) {
    drop(prepared);
}

pub(super) async fn commit_global_item_proposals(
    world: &SharedWorld,
    account: &str,
    revision: &mut i64,
    player: &PlayerState,
    actor_changed: bool,
    prepared: Vec<PreparedGlobalItem>,
) {
    world_job::on_world(world, |world| {
        let mut rows = Vec::with_capacity(prepared.len() + 1);
        if actor_changed {
            rows.push(world.rows_to_save(account, revision, player));
        }
        for prepared in prepared {
            let name = prepared.target.name.clone();
            if prepared.save_required && world.online.contains_key(&name) {
                world
                    .mailboxes
                    .messages
                    .post(&name, inventory_update(&prepared.target));
                world.online.insert(name.clone(), prepared.target);
                rows.extend(world.changed_rows(&name));
            }
            for text in prepared.post_commit_messages {
                world.mailboxes.messages.post(
                    &name,
                    S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text,
                    },
                );
            }
        }
        world.save_together(rows);
    })
    .await;
}

