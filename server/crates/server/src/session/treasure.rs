//! Session-owned readiness and atomic live-world publication for OpenTreasure.
use super::*;
use xlqy3_shared::models::NpcInstance;

fn target<'a>(map: &'a str, npc: &'a NpcInstance) -> crate::treasure::Target<'a> {
    crate::treasure::Target {
        map,
        name: &npc.template.name,
        kind: npc.entity_kind,
        interaction: npc.interaction,
        source_action: npc.source_action,
        source_class: npc.template.source_class,
        state: npc.state,
        x: npc.x,
        y: npc.y,
        ready_seconds: npc.template.speed,
    }
}

pub(super) fn try_begin_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    npc_id: &str,
    writer: &mut Out,
) -> Result<bool> {
    let w = &mut *world;
    let Some(npc) = w
        .maps
        .get(&player.location.map)
        .and_then(|map| map.find_npc(npc_id))
        .filter(|npc| npc.entity_kind == EntityKind::TaskObject)
        .cloned()
    else {
        return Ok(false);
    };
    let idle = player.actor.entity_state == EntityState::Stand
        && !player.motion.move_running
        && player.pending.pending_craft.is_none()
        && player.pending.pending_item_use.is_none()
        && player.pending.pending_resource_action.is_none()
        && player.cast.pending_skill_cast.is_none()
        && player.attack.basic_attack_phase == 0;
    let result = if idle {
        crate::treasure::authorize(
            player,
            &target(&player.location.map, &npc),
            crate::inventory::source_local_day_at(w.simulation_clock.unix_time_ms()),
        )
    } else {
        Err("当前状态不能打开宝箱".into())
    };
    let action = match result {
        Err(reason) => {
            // A rejected second click is not cancellation of the first opening.
            rejected_player_action(
                player,
                ActionKind::Interact,
                npc_id,
                if idle {
                    xlqy3_shared::tr!("打开宝箱")
                } else {
                    ""
                },
                &reason,
            )
        }
        Ok(authorized) => {
            let direction = movement::source_direction_from_vector(
                i32::from(npc.x) - i32::from(player.location.x),
                i32::from(npc.y) - i32::from(player.location.y),
            );
            movement::stand(player, direction);
            player.actor.entity_state = EntityState::Gather;
            player.pending.pending_resource_action = Some(PendingResourceAction {
                treasure: true,
                interaction: EntityInteraction::Item,
                npc_id: npc_id.into(),
                map_id: player.location.map.clone(),
                resource_name: npc.template.name.clone(),
                skill_id: String::new(),
                target_x: npc.x,
                target_y: npc.y,
                ticks_remaining: authorized.ready_seconds,
            });
            let action = player_action_result(
                player,
                ActionKind::Interact,
                ActionResultKind::Accepted,
                npc_id,
                xlqy3_shared::tr!("打开宝箱"),
                npc.x,
                npc.y,
                "",
                0,
                &player.location.map,
                "preparing",
            );
            if w.online.contains_key(&player.name) {
                w.online.insert(player.name.clone(), player.clone());
            }
            if let Some(map) = w.maps.get(&player.location.map) {
                map.broadcast(S2cMsg::NpcChanged {
                    npc: crate::world::player_view(player, &w.data),
                });
                map.broadcast(action.clone());
            }
            action
        }
    };
    writer.push(Outgoing::Message(action));
    Ok(true)
}

#[cfg(test)]
pub(super) async fn complete(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    let mut job_out = Out::new();
    let result = crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            let writer = &mut job_out;
            complete_in(account, revision, player, job_world, writer)
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

/// [`complete`] on the world itself (inside a world job).
pub(super) fn complete_in(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
) -> Result<()> {
    let Some(pending) = player
        .pending
        .pending_resource_action
        .clone()
        .filter(|p| p.treasure && p.ticks_remaining == 0)
    else {
        return Ok(());
    };
    let w = &mut *world;
    let result = (|| -> Result<_> {
        anyhow::ensure!(
            player.location.map == pending.map_id
                && player.actor.entity_state == EntityState::Gather
                && !player.motion.move_running,
            "开箱已取消"
        );
        let npc = w
            .maps
            .get(&pending.map_id)
            .and_then(|map| map.find_npc(&pending.npc_id))
            .ok_or_else(|| anyhow::anyhow!("宝箱已经消失"))?
            .clone();
        anyhow::ensure!(npc.template.name == pending.resource_name, "宝箱目标已变化");
        let scripts = w
            .data
            .task_ir
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("宝箱奖励资料不可用"))?;
        let opened = crate::treasure::stage(
            player,
            &target(&pending.map_id, &npc),
            npc.template.min_drop_count,
            npc.template.max_drop_count,
            crate::treasure::Catalogues {
                items: &w.data.items,
                skills: &w.data.skills,
                objectives: &w.data.task_objectives,
                scripts,
                drops: &w.source_drops,
            },
            crate::inventory::source_local_day_at(w.simulation_clock.unix_time_ms()),
            &mut rand::thread_rng(),
        )?;
        Ok((npc, opened))
    })();
    let mut effects = None;
    let action = match result {
        Err(error) => rejected_player_action(
            player,
            ActionKind::Interact,
            &pending.npc_id,
            xlqy3_shared::tr!("打开宝箱"),
            &format!("{error:#}"),
        ),
        Ok((npc, opened)) => {
            // No await between revalidation, key/reward commit and marking this
            // exact live chest dead. A competing player sees NPC_DIE next.
            *player = opened.player;
            w.source_drops = opened.drops;
            let owners: Vec<_> = opened
                .floor_items
                .iter()
                .map(|_| {
                    w.parties
                        .find_by_member_mut_for_loot(&player.name)
                        .map(|party| party.take_loot_owner(&player.name))
                        .unwrap_or_else(|| player.name.clone())
                })
                .collect();
            let map = w.maps.get_mut(&pending.map_id).expect("validated map");
            let live = map.find_npc_mut(&pending.npc_id).expect("validated chest");
            live.state = EntityState::Dead;
            live.relive_timer = live.template.respawn_secs;
            let mut rng = rand::thread_rng();
            let names = opened.floor_items.iter().map(|i| i.name.clone()).collect();
            map.broadcast(S2cMsg::NpcDied {
                id: npc.id,
                name: npc.template.name.clone(),
                drops: names,
                life_before_death: npc.hp.max(0),
            });
            for (item, owner) in opened.floor_items.into_iter().zip(owners) {
                let x = (i32::from(npc.x) + rng.gen_range(-64..=64)).clamp(0, 65535) as u16;
                let y = (i32::from(npc.y) + rng.gen_range(-32..=32)).clamp(0, 65535) as u16;
                let id = map.drop_item_with_rng(item, x, y, owner, &mut rng);
                let floor = map
                    .floor_items
                    .iter()
                    .find(|item| item.id == id)
                    .expect("new floor item");
                map.broadcast(S2cMsg::FloorItem {
                    item: crate::world::floor_item_view(floor),
                    appeared: true,
                });
            }
            w.publish_task_world_actions(opened.advance.world_actions);
            effects = Some(opened.advance.effects);
            player_action_result(
                player,
                ActionKind::Interact,
                ActionResultKind::Hit,
                &pending.npc_id,
                xlqy3_shared::tr!("打开宝箱"),
                npc.x,
                npc.y,
                "",
                0,
                &pending.map_id,
                "",
            )
        }
    };
    player.pending.pending_resource_action = None;
    movement::stand(player, player.location.move_direction);
    player.actor.entity_state = EntityState::Stand;
    w.snapshot_player_nonblocking(account, revision, player);
    if w.online.contains_key(&player.name) {
        w.online.insert(player.name.clone(), player.clone());
    }
    if let Some(map) = w.maps.get(&player.location.map) {
        map.broadcast(S2cMsg::NpcChanged {
            npc: crate::world::player_view(player, &w.data),
        });
        map.broadcast(action.clone());
    }
    writer.push(Outgoing::Message(action));
    if let Some(effects) = effects {
        for message in task_presentation_messages(&effects)
            .into_iter()
            .chain(task_mutation_messages_in(player, world, &effects))
        {
            writer.push(Outgoing::Message(message));
        }
        // Consuming a key changes the inventory even if a source reward roll misses.
        writer.push(Outgoing::Message(inventory_update(player)));
        writer.push(Outgoing::Message(crate::task_state::snapshot(
            player,
            &world.data,
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
