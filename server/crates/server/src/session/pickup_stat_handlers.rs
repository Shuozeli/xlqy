use super::*;

pub(super) async fn handle_pickup(
    drop_id: String,
    origin: CommandOrigin,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    floor_pickup_publications: &mut Vec<FloorPickupPublication>,
) -> Result<()> {
    item_ledger::now_because(Cause::of(Kind::Pickup, &player.map));
    // A world job (stage 3a, `session::world_job`).
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            // AutoPickItem sends only NM_PICK_ITEM; the original server does
            // not change the actor's action when it processes that packet.
            if origin == CommandOrigin::Client {
                enter_current_stand_state_in(player, job_world);
            }
            if player.dead {
                send!(
                    writer,
                    rejected_player_action(
                        player,
                        ActionKind::Pickup,
                        &drop_id,
                        "",
                        "invalid-state",
                    )
                );
                return Ok(());
            }
            if let Some((reason, text)) =
                pk_guards::same_ip_red_drop_refusal(job_world, player, &drop_id)
            {
                if origin != CommandOrigin::Assistant {
                    send!(writer, xlqy3_shared::chat_channel::refusal(text));
                }
                send!(
                    writer,
                    rejected_player_action(player, ActionKind::Pickup, &drop_id, "", reason)
                );
                return Ok(());
            }
            let reservation = world_job::run_in(job_world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| {
                    let free_party_owner = w
                        .parties
                        .find_by_member(&player.name)
                        .filter(|party| {
                            party.policy.item_mode == crate::party::PartyItemMode::Free
                        })
                        .map(crate::party::XlqyPartyExt::id_string);
                    w.maps
                        .get_mut(&player.map)
                        .ok_or("pickup-not-found")
                        .and_then(|m| {
                            m.pickup_item(
                                &drop_id,
                                player.x,
                                player.y,
                                &player.name,
                                free_party_owner.as_deref(),
                            )
                        })
                })
            });
            if let Ok(reservation) = reservation {
                let fi = &reservation.item;
                let added = world_job::run_in(job_world, player, |world, job_player| {
                    world_job::with_player(world, job_player, |world, player| {
                        world
                            .data
                            .items
                            .validate_slot(&fi.item)
                            .map_err(|_| "invalid-source-item")
                            .and_then(|_| {
                                // Source PickUpItem: a full bag puts the item
                                // on the cursor (m_PickItem) instead of refusing.
                                crate::inventory::receive_source_item(
                                    &mut player.inventory,
                                    &world.data.items,
                                    fi.item.clone(),
                                )
                                .map(|_| ())
                                .map_err(|error| error.0)
                            })
                    })
                });
                if let Err(reason) = added {
                    let w = &mut *job_world;
                    if let Some(map) = w.maps.get_mut(&player.map) {
                        map.floor_items.insert(
                            reservation.index.min(map.floor_items.len()),
                            reservation.item,
                        );
                    }
                    send!(
                        writer,
                        rejected_player_action(player, ActionKind::Pickup, &drop_id, "", reason)
                    );
                    return Ok(());
                }
                crate::player_log::pickup(player, &fi.item.name, fi.item.quantity);
                let action = player_action_result(
                    player,
                    ActionKind::Pickup,
                    ActionResultKind::Accepted,
                    &fi.id,
                    "",
                    fi.x,
                    fi.y,
                    &fi.item.name,
                    u32::from(fi.item.quantity),
                    &player.map,
                    "",
                );
                send!(writer, action.clone());
                floor_pickup_publications.push(FloorPickupPublication {
                    map_id: player.map.clone(),
                    item: fi.clone(),
                    index: reservation.index,
                    action,
                });
                // GetItem → SendSpcGetItem (GameServer GameMain.cpp:2933):
                // `receive_source_item` recorded the receipt whose
                // RecvSpcGetItem line the command-end drain prints.
                writer.push(Outgoing::Message(S2cMsg::Inventory {
                    inv: player.inventory.clone(),
                    gold: player.gold,
                    store_gold: player.store_gold,
                    item_gold: player.item_gold,
                    cloth_appearance: player.cloth_appearance,
                    weapon_appearance: player.weapon_appearance,
                }));
            } else if let Err(reason) = reservation {
                send!(
                    writer,
                    rejected_player_action(player, ActionKind::Pickup, &drop_id, "", reason)
                );
            }
            Ok(())
        })
    })
    .await
}

pub(super) async fn handle_alloc_stat(
    stat: String,
    points: i32,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    player_state_publications: &mut Vec<PlayerStatePublication>,
) -> Result<()> {
    // A world job (stage 3a, `session::world_job`).
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            let writer = &mut job_out;
            if player.base_pts < points || points <= 0 {
                writer.push(Outgoing::Message(xlqy3_shared::chat_channel::refusal(
                    xlqy3_shared::tr!("没有足够的潜能点 (有 {})", player.base_pts),
                )));
            } else {
                player.base_pts -= points;
                let ok = match stat.as_str() {
                    "strength" => {
                        player.strength += points;
                        true
                    }
                    "celerity" => {
                        player.celerity += points;
                        true
                    }
                    "body" => {
                        player.body += points;
                        true
                    }
                    "soul" => {
                        player.soul += points;
                        true
                    }
                    other => {
                        player.base_pts += points;
                        writer.push(Outgoing::Message(xlqy3_shared::chat_channel::refusal(
                            xlqy3_shared::tr!("未知属性: {}", other),
                        )));
                        false
                    }
                };
                if ok {
                    let w = &mut *job_world;
                    crate::equipment::recalculate_player(
                        player,
                        &w.data.items,
                        crate::inventory::source_local_day(),
                    );
                    crate::effects::clamp_player_resources(player, &w.data.skills);
                    w.data.mounts.synchronize_player(player);
                    player_state_publications.push(PlayerStatePublication {
                        player: player.clone(),
                    });
                    writer.push(Outgoing::Message(attr_update_with(player, &job_world.data)));
                }
            }
            Ok(())
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}
