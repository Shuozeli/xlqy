use super::*;

pub(super) fn task_item_selection<'a>(
    player: &'a PlayerState,
    intent: &crate::inventory::ItemScriptUse,
) -> Option<&'a xlqy3_shared::models::ItemSlot> {
    let slots = match intent.container {
        ItemContainer::Bag => &player.inventory.bag,
        ItemContainer::Quick => &player.inventory.quick,
        _ => return None,
    };
    slots
        .get(usize::from(intent.slot))?
        .as_ref()
        .filter(|item| *item == &intent.selected_item)
}

#[cfg(test)]
pub(super) async fn prepare_source_task_teleport(
    before: &PlayerState,
    player: &mut PlayerState,
    interaction_id: &str,
    world: &SharedWorld,
    writer: &mut Out,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
) -> Result<()> {
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            let writer = &mut job_out;
            prepare_source_task_teleport_in(
                before,
                player,
                interaction_id,
                job_world,
                writer,
                teleport_publications,
                session_teleport_publications,
            )
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

/// [`prepare_source_task_teleport`] on the world itself (inside a world job).
pub(super) fn prepare_source_task_teleport_in(
    before: &PlayerState,
    player: &mut PlayerState,
    interaction_id: &str,
    world: &mut crate::world::World,
    writer: &mut Out,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
) -> Result<()> {
    if before.map != player.map {
        cancel_pending_skill_cast(player);
    }
    // EnterMap below makes the source client DoStand, even within one map.
    stand_after_enter_map(player);
    // A task teleport (even within one map) relocates the 聚气 actor.
    player.pending_item_use = None;
    let destination_map = player.map.clone();
    if before.map != destination_map {
        crate::task_objectives::advance(
            player,
            xlqy3_shared::models::TaskObjectiveKind::Travel,
            &destination_map,
            1,
        )?;
    }

    let (view, npcs, items, pk_mode, map_rx) = {
        world.ensure_map_populated(&player.map);
        let map = world
            .maps
            .get(&player.map)
            .ok_or_else(|| anyhow::anyhow!("source task destination map is not loaded"))?;
        (
            world.client_view(&player.map, player.x, player.y),
            world.visible_entities_at(&player.map, player.x, player.y, &player.name),
            world.visible_floor_items_at(&player.map, player.x, player.y),
            map.pk_mode,
            Some(map.subscribe()),
        )
    };
    let action = player_action_result(
        player,
        ActionKind::Teleport,
        ActionResultKind::Accepted,
        &format!("task-teleport/{interaction_id}"),
        "",
        player.x,
        player.y,
        "",
        0,
        &player.map,
        "",
    );
    send!(writer, action.clone());
    // Owned before the statement: a guard temporary would live through it.
    let portals = world.data.source_portals.portal_markers(&player.map);
    npc_motion::write_projection_in(
        world,
        &player.map,
        writer,
        S2cMsg::EnterMap {
            map_id: player.map.clone(),
            x: player.x,
            y: player.y,
            direction: Some(player.move_direction),
            npcs: npcs.clone(),
            items: items.clone(),
            pk_mode,
            portals,
        },
    )?;
    session_teleport_publications.push(SessionTeleportPublication {
        map_rx,
        visibility: SessionVisibility::new_with_items(
            &player.name,
            &player.map,
            view,
            &npcs,
            &items,
        ),
    });
    teleport_publications.push(TeleportPublication {
        old_map: before.map.clone(),
        old_player: before.clone(),
        player: player.clone(),
        action,
    });
    Ok(())
}

pub(super) fn task_presentation_messages(effects: &crate::task_ir::TaskMutationEffects) -> Vec<S2cMsg> {
    effects
        .presentations
        .iter()
        .map(|presentation| match presentation {
            crate::task_ir::TaskPresentationEvent::SystemMessage(text) => S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: text.clone(),
            },
            crate::task_ir::TaskPresentationEvent::ActorEffect(effect) => effect.message(),
            crate::task_ir::TaskPresentationEvent::VisibleTaskLogDeletion(deletion) => {
                deletion.message()
            }
            crate::task_ir::TaskPresentationEvent::Panel {
                kind,
                value,
                npc_id,
            } => S2cMsg::TaskPanel {
                kind: *kind,
                value: value.clone(),
                npc_id: npc_id.clone(),
            },
        })
        .collect()
}

#[cfg(test)]
pub(super) async fn task_mutation_messages(
    player: &mut PlayerState,
    world: &crate::world::SharedWorld,
    effects: &crate::task_ir::TaskMutationEffects,
) -> Vec<S2cMsg> {
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            task_mutation_messages_in(player, job_world, effects)
        })
    })
    .await
}

pub(super) fn task_mutation_messages_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    effects: &crate::task_ir::TaskMutationEffects,
) -> Vec<S2cMsg> {
    if effects.inventory_changed
        || effects.attributes_changed
        || effects.skills_changed
        || effects.leveled_up
    {
        crate::equipment::recalculate_player(
            player,
            &world.data.items,
            crate::inventory::source_local_day(),
        );
        crate::effects::clamp_player_resources(player, &world.data.skills);
        world.data.mounts.synchronize_player(player);
        if effects.leveled_up {
            crate::effects::refill_player_resources_to_effective_max(player, &world.data.skills);
        }
    }

    let mut messages = Vec::new();
    messages.extend(
        effects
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
    if effects.inventory_changed || effects.appearance_changed {
        messages.push(inventory_update(player));
    } else if effects.gold_changed {
        messages.push(S2cMsg::GoldUpdate {
            gold: player.gold,
            store_gold: player.store_gold,
        });
    }
    messages.extend(
        effects
            .craft_results
            .iter()
            .map(|result| S2cMsg::CraftResult {
                phase: xlqy3_shared::models::CraftPhase::Completed,
                ok: result.ok,
                action: u8::MAX,
                operation: result.operation.clone(),
                recipe: String::new(),
                output: result.output.clone(),
                quantity: 1,
                consumed: result.consumed.clone(),
                reason: result.reason.clone(),
                delay_seconds: 0,
                gold: result.gold,
                numen: result.numen,
                skill_name: String::new(),
                skill_level: 0,
                skill_exp: 0,
                remaining: 0,
            }),
    );
    if effects.equipment_upgrade_opened {
        messages.push(equipment_upgrade::opened_in(player, world));
    }
    if let Some(prompt) = effects.enhance_prompt.as_ref() {
        messages.push(equipment_enhance::confirm_prompt(player, prompt.clone()));
    }
    if effects.fame_changed || effects.honor_changed {
        messages.push(world.data.pk_rules.pk_update_msg(player));
    }
    if effects.leveled_up {
        messages.push(S2cMsg::LevelUp {
            level: player.level,
            base_pts: player.base_pts,
        });
        messages.push(crate::session::level_effect::publish_player_level_effect_in(player, world));
    }
    if effects.attributes_changed {
        messages.push(attr_update_with(player, &world.data));
    }
    if effects.skills_changed {
        messages.push(S2cMsg::SkillList {
            skills: player.skills.clone().into_inner(),
            quick_skill_ids: player.quick_skill_ids.to_vec(),
        });
    }
    if effects.state_changed || effects.attributes_changed || effects.skills_changed {
        messages.push(state_update_with(player, &world.data));
    }
    messages
}
