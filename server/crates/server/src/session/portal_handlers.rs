use super::*;

pub(super) async fn handle_use_portal(
    portal_id: String,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
) -> Result<()> {
    // A world job (stage 3a, `session::world_job`).
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            let writer = &mut job_out;
            let (authorized, source_failure_message) = {
                let w = &mut *job_world;
                let loaded_maps = w.maps.keys().map(String::as_str).collect::<HashSet<_>>();
                let current_npcs = w
                    .maps
                    .get(&player.map)
                    .map(|map| map.npcs.as_slice())
                    .unwrap_or(&[]);
                (
                    w.data.source_portals.authorize(
                        player,
                        &portal_id,
                        current_npcs,
                        &loaded_maps,
                    ),
                    w.data
                        .source_portals
                        .failure_message(&portal_id)
                        .to_string(),
                )
            };
            let authorized = match authorized {
                Ok(authorized) => authorized,
                Err(error) => {
                    send!(
                        writer,
                        rejected_player_action(
                            player,
                            ActionKind::Teleport,
                            &portal_id,
                            "",
                            error.reason(),
                        )
                    );
                    if !source_failure_message.is_empty() {
                        send!(
                            writer,
                            S2cMsg::Chat {
                                channel: xlqy3_shared::chat_channel::SYSTEM,
                                from: String::new(),
                                to: String::new(),
                                text: source_failure_message,
                            }
                        );
                    }
                    return Ok(());
                }
            };
            for closed in crate::world::task_dialogues::end_for_travel(job_world, player) {
                send!(writer, closed);
            }
            let old_player = player.clone();
            let old_map = old_player.map.clone();
            let action = player_action_result(
                player,
                ActionKind::Teleport,
                ActionResultKind::Accepted,
                &authorized.id,
                "",
                authorized.destination_x,
                authorized.destination_y,
                "",
                0,
                &authorized.destination_map,
                "",
            );
            // The map receiver is replaced below, so the initiating session
            // cannot consume its old-map broadcast. Deliver the same accepted
            // result directly before EnterMap.
            send!(writer, action.clone());
            player.gold -= authorized.cost_gold;
            if authorized.cost_gold > 0 {
                send!(
                    writer,
                    S2cMsg::GoldUpdate {
                        gold: player.gold,
                        store_gold: player.store_gold,
                    }
                );
            }
            player.map = authorized.destination_map;
            player.x = authorized.destination_x;
            player.y = authorized.destination_y;
            player.move_direction = authorized.direction;
            stand_after_enter_map(player);
            cancel_pending_skill_cast(player);
            crate::task_objectives::advance(
                player,
                xlqy3_shared::models::TaskObjectiveKind::Interact,
                &portal_id,
                1,
            )?;
            let destination_map = player.map.clone();
            crate::task_objectives::advance(
                player,
                xlqy3_shared::models::TaskObjectiveKind::Travel,
                &destination_map,
                1,
            )?;
            let (view, npcs, items, pk_mode, new_map_rx) = {
                let w = &mut *job_world;
                w.ensure_map_populated(&player.map);
                let view = w.client_view(&player.map, player.x, player.y);
                let map_state = match w.maps.get(&player.map) {
                    Some(map) => {
                        let entities = w.visible_entities_in(&player.map, &view, &player.name);
                        (
                            view,
                            entities,
                            w.visible_floor_items_at(&player.map, player.x, player.y),
                            map.pk_mode,
                            Some(map.subscribe()),
                        )
                    }
                    None => (view, vec![], vec![], 1, None),
                };
                map_state
            };
            session_teleport_publications.push(SessionTeleportPublication {
                map_rx: new_map_rx,
                visibility: SessionVisibility::new_with_items(
                    &player.name,
                    &player.map,
                    view,
                    &npcs,
                    &items,
                ),
            });
            // Owned before the statement: a guard temporary would live through it.
            let portals = job_world.data.source_portals.portal_markers(&player.map);
            npc_motion::write_projection_in(
                job_world,
                &player.map,
                writer,
                S2cMsg::EnterMap {
                    map_id: player.map.clone(),
                    x: player.x,
                    y: player.y,
                    direction: Some(player.move_direction),
                    npcs,
                    items,
                    pk_mode,
                    portals,
                },
            )?;
            teleport_publications.push(TeleportPublication {
                old_map,
                old_player,
                player: player.clone(),
                action,
            });
            Ok(())
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}
