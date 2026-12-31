use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) async fn handle_vending_command(
    command: VendingCommand,
    target_id: String,
    slot: u8,
    unit_price: u64,
    advertisement: String,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    player_state_publications: &mut Vec<PlayerStatePublication>,
) -> Result<()> {
    match command {
        VendingCommand::SetAdvertisement => {
            let outcome = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    crate::vending::set_advertisement(player, &advertisement)
                })
            })
            .await;
            match outcome {
                Ok(()) => {
                    player_state_publications.push(PlayerStatePublication {
                        player: player.clone(),
                    });
                    send!(
                        writer,
                        vending_result(
                            player,
                            command,
                            true,
                            "",
                            &crate::world::player_entity_id(&player.name),
                            slot,
                            "",
                            0,
                            0,
                            0,
                        )
                    );
                }
                Err(error) => send!(
                    writer,
                    vending_result(
                        player,
                        command,
                        false,
                        error.0,
                        &crate::world::player_entity_id(&player.name),
                        slot,
                        "",
                        0,
                        0,
                        0,
                    )
                ),
            }
        }
        VendingCommand::Start => {
            let proximity = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    let near_npc = world.maps.get(&player.map).is_some_and(|map| {
                        map.npcs.iter().any(|npc| {
                            npc.x.abs_diff(player.x) <= crate::vending::SOURCE_NEAR_NPC_X
                                && npc.y.abs_diff(player.y) <= crate::vending::SOURCE_NEAR_NPC_Y
                        })
                    });
                    let near_player = world.online.values().any(|other| {
                        other.name != player.name
                            && other.map == player.map
                            && other.x.abs_diff(player.x) <= crate::vending::SOURCE_NEAR_NPC_X
                            && other.y.abs_diff(player.y) <= crate::vending::SOURCE_NEAR_NPC_Y
                    });
                    crate::vending::StartProximity {
                        near_npc,
                        near_player,
                    }
                })
            })
            .await;
            match world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    if let Some(reason) = crate::trading::refusal(job_world, player, None) {
                        return Err(crate::vending::VendingError(reason));
                    }
                    crate::vending::start(
                        player,
                        proximity,
                        crate::inventory::source_local_day(),
                    )
                })
            })
            .await
            {
                Ok(()) => {
                    world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |_, player| {
                            clear_basic_attack(player)
                        })
                    })
                    .await;
                    player_state_publications.push(PlayerStatePublication {
                        player: player.clone(),
                    });
                    send!(
                        writer,
                        vending_result(
                            player,
                            command,
                            true,
                            "",
                            &crate::world::player_entity_id(&player.name),
                            0,
                            "",
                            0,
                            0,
                            0,
                        )
                    );
                    send!(writer, state_update(player, world).await);
                }
                Err(error) => {
                    send!(
                        writer,
                        vending_result(
                            player,
                            command,
                            false,
                            error.0,
                            &crate::world::player_entity_id(&player.name),
                            0,
                            "",
                            0,
                            0,
                            0,
                        )
                    );
                    explain_trade_lock(player, world, writer, error.0).await?;
                }
            }
        }
        VendingCommand::Stop => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    crate::vending::stop(player);
                })
            })
            .await;
            player_state_publications.push(PlayerStatePublication {
                player: player.clone(),
            });
            send!(
                writer,
                vending_result(
                    player,
                    command,
                    true,
                    "",
                    &crate::world::player_entity_id(&player.name),
                    0,
                    "",
                    0,
                    0,
                    0,
                )
            );
            send!(writer, state_update(player, world).await);
        }
        VendingCommand::SetPrice => {
            let outcome = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    crate::vending::set_price(player, slot, unit_price, &world.data.items)
                })
            })
            .await;
            match outcome {
                Ok(item_name) => {
                    player_state_publications.push(PlayerStatePublication {
                        player: player.clone(),
                    });
                    send!(
                        writer,
                        vending_result(
                            player,
                            command,
                            true,
                            "",
                            &crate::world::player_entity_id(&player.name),
                            slot,
                            &item_name,
                            0,
                            unit_price,
                            0,
                        )
                    );
                    send!(writer, inventory_update(player));
                }
                Err(error) => send!(
                    writer,
                    vending_result(
                        player,
                        command,
                        false,
                        error.0,
                        &crate::world::player_entity_id(&player.name),
                        slot,
                        "",
                        0,
                        unit_price,
                        0,
                    )
                ),
            }
        }
        VendingCommand::View => {
            let view = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    world
                        .online
                        .values()
                        .find(|seller| {
                            crate::world::player_entity_id(&seller.name) == target_id
                                && seller.name != player.name
                                && seller.map == player.map
                                && seller.x.abs_diff(player.x) < crate::vending::SOURCE_VIEW_WIDTH
                                && seller.y.abs_diff(player.y) < crate::vending::SOURCE_VIEW_HEIGHT
                        })
                        .and_then(|seller| {
                            let now_ms = world.simulation_clock.unix_time_ms();
                            crate::vending::listings(
                                seller,
                                &world.data.items,
                                crate::inventory::source_local_day(),
                            )
                            .ok()
                            .map(|mut listings| {
                                for listing in &mut listings {
                                    crate::v3_service::V3RuntimeService::refresh_slot_v3_timers(
                                        &mut listing.item,
                                        now_ms,
                                    );
                                }
                                (seller.name.clone(), seller.sale_ad.clone(), listings)
                            })
                        })
                })
            })
            .await;
            if let Some((seller_name, advertisement, listings)) = view {
                send!(
                    writer,
                    S2cMsg::VendingView {
                        seller_id: target_id,
                        seller_name,
                        advertisement,
                        listings,
                    }
                );
            } else {
                send!(
                    writer,
                    vending_result(
                        player,
                        command,
                        false,
                        "seller-unavailable",
                        &target_id,
                        0,
                        "",
                        0,
                        0,
                        0,
                    )
                );
            }
        }
        VendingCommand::ViewWords | VendingCommand::PostWord | VendingCommand::DeleteWord => {
            let outcome = execute_vending_words_command(
                player,
                world,
                command,
                &target_id,
                slot,
                &advertisement,
            )
            .await;
            match outcome {
                Ok((seller_id, seller_name, words, local_changed)) => {
                    if local_changed {
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                    }
                    send!(
                        writer,
                        S2cMsg::VendingWords {
                            seller_id,
                            seller_name,
                            words,
                        }
                    );
                }
                Err(error) => send!(
                    writer,
                    vending_result(
                        player, command, false, error.0, &target_id, slot, "", 0, 0, 0,
                    )
                ),
            }
        }
        VendingCommand::Buy | VendingCommand::Unspecified => send!(
            writer,
            vending_result(
                player,
                command,
                false,
                "invalid-vending-command",
                &target_id,
                slot,
                "",
                0,
                unit_price,
                0,
            )
        ),
    }
    Ok(())
}
