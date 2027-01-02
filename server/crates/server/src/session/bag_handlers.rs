use super::*;

pub(super) async fn handle_store_batch(
    deposit: bool,
    picks: &[(u16, u64)],
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) {
    let result = world_job::run(world, player, |world, player| {
        world_job::with_player(world, player, |world, player| {
            if deposit {
                if let Some(refusal) =
                    pk_guards::move_item_refusal(player, ItemContainer::Bag, ItemContainer::Store)
                {
                    return Err(refusal);
                }
            }
            if player.item_lock {
                return Err((
                    "item-locked",
                    xlqy3_shared::tr!("物品已锁定，请先解锁再批量存取。").to_string(),
                ));
            }
            crate::inventory::store_batch(&mut player.inventory, &world.data.items, deposit, picks)
                .map_err(|e| {
                    let text = match e.0 {
                        "no-batch-space" if deposit => {
                            xlqy3_shared::tr!("仓库空间不足，本批未存入。请腾出空格或减少选择。")
                        }
                        "no-batch-space" => xlqy3_shared::tr!("背包空间不足，本批未取出。请腾出空格或减少选择。"),
                        "stale-selection" => xlqy3_shared::tr!("所选物品已变化，本批未移动。请重新选择。"),
                        _ => xlqy3_shared::tr!("所选物品无法批量存取，本批未移动。请检查后重选。"),
                    };
                    (e.0, text.to_string())
                })
        })
    })
    .await;
    match result {
        Ok(()) => {
            let receipt = if deposit {
                xlqy3_shared::tr!("已存入 {} 组物品。", picks.len())
            } else {
                xlqy3_shared::tr!("已取出 {} 组物品。", picks.len())
            };
            send!(
                writer,
                xlqy3_shared::chat_channel::system_text(receipt)
            );
            send!(writer, inventory_update(player));
        }
        Err((reason, text)) => {
            send!(writer, xlqy3_shared::chat_channel::refusal(text));
            send!(
                writer,
                rejected_player_action(player, ActionKind::ItemMove, "", "", reason)
            );
        }
    }
}

pub(super) async fn handle_sort_bag(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    match world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            crate::inventory::sort_bag(&mut player.inventory)
        })
    })
    .await
    {
        Ok(moved) => {
            send!(
                writer,
                player_action_result(
                    player,
                    ActionKind::ItemMove,
                    ActionResultKind::Accepted,
                    "",
                    "",
                    0,
                    0,
                    "",
                    moved as u32,
                    &player.map,
                    "",
                )
            );
            send!(writer, inventory_update(player));
        }
        Err(error) => send!(
            writer,
            rejected_player_action(player, ActionKind::ItemMove, "", "", error.0)
        ),
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn handle_move_item(
    from_container: ItemContainer,
    from_slot: u16,
    to_container: ItemContainer,
    to_slot: u16,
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
            if let Some((reason, text)) =
                pk_guards::move_item_refusal(player, from_container, to_container)
            {
                send!(writer, xlqy3_shared::chat_channel::refusal(text));
                send!(
                    writer,
                    rejected_player_action(player, ActionKind::ItemMove, "", "", reason)
                );
                return Ok(());
            }
            // Guard V3 stalled equipment proxies (`item_uid != 0`): they may only be
            // rearranged within `Sale` or atomically reclaimed back to the V3 infinite
            // equip bag via `Sale -> Bag`, NEVER escaped to `Store`/`Equip`/`Craft`/`Quick`.
            let src_v3_uid = match from_container {
                ItemContainer::Sale => player
                    .inventory
                    .sale
                    .get(usize::from(from_slot))
                    .and_then(|s| s.as_ref())
                    .map(|s| s.item_uid)
                    .unwrap_or(0),
                ItemContainer::Bag => player
                    .inventory
                    .bag
                    .get(usize::from(from_slot))
                    .and_then(|s| s.as_ref())
                    .map(|s| s.item_uid)
                    .unwrap_or(0),
                ItemContainer::Store => player
                    .inventory
                    .store
                    .get(usize::from(from_slot))
                    .and_then(|s| s.as_ref())
                    .map(|s| s.item_uid)
                    .unwrap_or(0),
                ItemContainer::Craft => player
                    .inventory
                    .craft
                    .get(usize::from(from_slot))
                    .and_then(|s| s.as_ref())
                    .map(|s| s.item_uid)
                    .unwrap_or(0),
                _ => 0,
            };
            if src_v3_uid != 0 {
                if from_container == ItemContainer::Sale && to_container == ItemContainer::Bag {
                    let item_name = player
                        .inventory
                        .sale
                        .get(usize::from(from_slot))
                        .and_then(|s| s.as_ref())
                        .map(|s| s.name.clone())
                        .unwrap_or_default();
                    if job_world.v3.reclaim_stalled_equip(player, src_v3_uid) {
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                        let told = xlqy3_shared::tr!("已从摊位取回装备至无限装备背包");
                        writer.push(Outgoing::v3_answer(true, told.into()));
                        send!(
                            writer,
                            player_action_result(
                                player,
                                ActionKind::ItemMove,
                                ActionResultKind::Accepted,
                                "",
                                "",
                                0,
                                0,
                                &item_name,
                                1,
                                &player.map,
                                "",
                            )
                        );
                        send!(writer, inventory_update(player));
                        return Ok(());
                    }
                } else if !(from_container == ItemContainer::Sale
                    && to_container == ItemContainer::Sale)
                {
                    send!(
                        writer,
                        rejected_player_action(
                            player,
                            ActionKind::ItemMove,
                            "",
                            "",
                            "v3-stalled-equip-must-reclaim-to-bag",
                        )
                    );
                    return Ok(());
                }
            }
            let equipment_move =
                from_container == ItemContainer::Equip || to_container == ItemContainer::Equip;
            let outcome = world_job::run_in(job_world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    if equipment_move {
                        crate::equipment::move_item(
                            player,
                            &world.data.items,
                            from_container,
                            from_slot,
                            to_container,
                            to_slot,
                            crate::inventory::source_local_day(),
                        )
                        .map_err(|error| error.0)
                    } else {
                        crate::inventory::move_item(
                            &mut player.inventory,
                            &world.data.items,
                            from_container,
                            from_slot,
                            to_container,
                            to_slot,
                        )
                        .map_err(|error| error.0)
                    }
                })
            });
            match outcome {
                Ok(change) => {
                    if equipment_move {
                        let world = &mut *job_world;
                        crate::effects::clamp_player_resources(player, &world.data.skills);
                        world.data.mounts.synchronize_player(player);
                        if !player.is_mounted() {
                            movement::reset_run(player);
                            clear_basic_attack(player);
                        }
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                        // Push authoritative updated Combat Power immediately so the
                        // 《魔域》-style CP emblem & surge celebration fire on gear swap!
                        writer.push(Outgoing::v3_state());
                    } else if from_container == ItemContainer::Sale
                        || to_container == ItemContainer::Sale
                    {
                        if from_container == ItemContainer::Sale
                            && to_container == ItemContainer::Bag
                        {
                            let reclaimed_uid = player
                                .inventory
                                .bag
                                .get(usize::from(to_slot))
                                .and_then(|s| s.as_ref())
                                .map(|s| s.item_uid)
                                .unwrap_or(0);
                            if reclaimed_uid != 0
                                && job_world.v3.reclaim_stalled_equip(player, reclaimed_uid)
                            {
                                let told = xlqy3_shared::tr!("已从摊位取回装备至无限装备背包");
                                writer.push(Outgoing::v3_answer(true, told.into()));
                            }
                        }
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                    }
                    send!(
                        writer,
                        player_action_result(
                            player,
                            ActionKind::ItemMove,
                            ActionResultKind::Accepted,
                            "",
                            "",
                            0,
                            0,
                            &change.name,
                            u32::from(change.quantity),
                            &player.map,
                            "",
                        )
                    );
                    send!(writer, inventory_update(player));
                    if equipment_move {
                        send!(writer, mount_appearance(player, &job_world.data));
                        send!(writer, attr_update_with(player, &job_world.data));
                        send!(writer, state_update_with(player, &job_world.data));
                    }
                }
                Err(error) => send!(
                    writer,
                    rejected_player_action(player, ActionKind::ItemMove, "", "", error)
                ),
            }
            Ok(())
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

pub(super) async fn handle_split_item(
    from_slot: u16,
    quantity: u16,
    to_slot: u16,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    let outcome = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            crate::inventory::split_item(
                &mut player.inventory,
                &world.data.items,
                from_slot,
                quantity,
                to_slot,
            )
        })
    })
    .await;
    match outcome {
        Ok(change) => {
            send!(
                writer,
                player_action_result(
                    player,
                    ActionKind::ItemSplit,
                    ActionResultKind::Accepted,
                    "",
                    "",
                    0,
                    0,
                    &change.name,
                    u32::from(change.quantity),
                    &player.map,
                    "",
                )
            );
            send!(writer, inventory_update(player));
        }
        Err(error) => send!(
            writer,
            rejected_player_action(player, ActionKind::ItemSplit, "", "", error.0)
        ),
    }
    Ok(())
}

pub(super) async fn handle_drop_item(
    bag_slot: u16,
    quantity: u16,
    discard_guard: u64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    if let Some((reason, text)) = pk_guards::drop_item_refusal(player) {
        send!(writer, xlqy3_shared::chat_channel::refusal(text));
        send!(
            writer,
            rejected_player_action(player, ActionKind::ItemDiscard, "", "", reason)
        );
        return Ok(());
    }
    let outcome = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            crate::inventory::discard_if_current(
                discard_guard,
                player,
                &world.data.items,
                bag_slot,
                quantity,
                crate::inventory::source_local_day(),
            )
        })
    })
    .await;
    match outcome {
        Ok(change) => {
            send!(
                writer,
                player_action_result(
                    player,
                    ActionKind::ItemDiscard,
                    ActionResultKind::Accepted,
                    "",
                    "",
                    0,
                    0,
                    &change.name,
                    u32::from(change.quantity),
                    &player.map,
                    "",
                )
            );
            send!(writer, inventory_update(player));
        }
        Err(error) => send!(
            writer,
            rejected_player_action(player, ActionKind::ItemDiscard, "", "", error.0)
        ),
    }
    Ok(())
}
