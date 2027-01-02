use super::*;
use xlqy3_shared::models::C2sMsg;

#[allow(unused_variables, clippy::too_many_arguments)]
pub(super) async fn handle(msg: C2sMsg, ctx: &mut MsgCtx<'_>) -> Result<()> {
    let origin = ctx.origin;
    let now_ms = ctx.now_ms;
    let simulation_clock = &ctx.simulation_clock;
    let player = &mut *ctx.player;
    let world = ctx.world;
    let writer = &mut *ctx.writer;
    let map_rx = &mut *ctx.map_rx;
    let visibility = &mut *ctx.visibility;
    let publications = &mut *ctx.publications;
    let teleport_publications = &mut *ctx.teleport_publications;
    let session_teleport_publications = &mut *ctx.session_teleport_publications;
    let floor_pickup_publications = &mut *ctx.floor_pickup_publications;
    let player_state_publications = &mut *ctx.player_state_publications;
    let task_dialogue_publications = &mut *ctx.task_dialogue_publications;
    let task_world_publications = &mut *ctx.task_world_publications;
    let deleted_character_counts = ctx.deleted_character_counts;
    let active_character_names = ctx.active_character_names;
    let task_database_actions = &mut *ctx.task_database_actions;

    match msg {
        C2sMsg::OpenShop {
            shop_id,
            npc_id,
            cash_menu,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    if cash_menu {
                        if !shop_id.is_empty() || !npc_id.is_empty() || player.dead {
                            send!(
                                writer,
                                rejected_shop_result(
                                    player,
                                    "invalid-cash-menu-request",
                                    &shop_id,
                                    "",
                                    0
                                )
                            );
                            return Ok(());
                        }
                        let active_node = job_world
                            .task_dialogues
                            .get(&player.name)
                            .and_then(crate::task_ir::TaskDialogueSession::pending_message);
                        if let Some(active_node) = active_node {
                            send!(
                                writer,
                                xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!(
                                    "请先完成当前对话"
                                ))
                            );
                            send!(writer, active_node);
                            return Ok(());
                        }
                        if crate::v3_rules::is_cash_shop_enabled() {
                            if let Some(shop) =
                                job_world.data.shops.shop("cash/藏珍阁/其他").cloned()
                            {
                                let items = job_world.data.shops.list(
                                    &shop,
                                    &job_world.data.items,
                                    crate::inventory::source_local_day(),
                                );
                                send!(
                                    writer,
                                    S2cMsg::ShopList {
                                        shop_id: shop.id,
                                        kind: shop.kind,
                                        npc_id: String::new(),
                                        npc_name: xlqy3_shared::tr!("藏珍阁（纯钱结算）").into(),
                                        items,
                                    }
                                );
                                return Ok(());
                            }
                        }
                        execute_source_detached_client_script_in(
                            SOURCE_CASH_SHOP_MENU_SCRIPT_ID,
                            "cash-shop-menu",
                            player,
                            job_world,
                            visibility,
                            writer,
                            teleport_publications,
                            session_teleport_publications,
                            player_state_publications,
                            task_dialogue_publications,
                            task_world_publications,
                            deleted_character_counts,
                            active_character_names,
                            task_database_actions,
                        )?;
                        return Ok(());
                    }
                    let outcome = world_job::run_in(job_world, player, |world, job_player| {
                        world_job::with_player(world, job_player, |world, player| {
                            // Original assistant loads the shop list locally, including in
                            // the field. Buying/selling still reauthorizes against the map.
                            let catalogue = if npc_id.is_empty()
                                && world
                                    .data
                                    .shops
                                    .shop(&shop_id)
                                    .is_some_and(|shop| shop.kind == ShopKind::Normal)
                            {
                                crate::shop::assistant_catalogue(&world.data.shops, &shop_id)
                                    .map(|shop| (shop.clone(), String::new()))
                                    .map_err(|error| error.0)
                            } else {
                                authorize_shop(&world, player, &shop_id, &npc_id)
                            };
                            catalogue.map(|(shop, npc_name)| {
                                let items = world.data.shops.list(
                                    &shop,
                                    &world.data.items,
                                    crate::inventory::source_local_day(),
                                );
                                (shop, npc_name, items)
                            })
                        })
                    });
                    match outcome {
                        Ok((shop, npc_name, items)) => send!(
                            writer,
                            S2cMsg::ShopList {
                                shop_id,
                                kind: shop.kind,
                                npc_id,
                                npc_name,
                                items,
                            }
                        ),
                        Err(reason) => send!(
                            writer,
                            rejected_shop_result(player, reason, &shop_id, "", 0)
                        ),
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::BuyItem {
            shop_id,
            npc_id,
            item_name,
            quantity,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let outcome = world_job::run_in(job_world, player, |world, job_player| {
                        world_job::with_player(world, job_player, |world, player| {
                            match authorize_shop(&world, player, &shop_id, &npc_id) {
                                Ok((shop, _)) => {
                                    let mut rng = rand::rngs::SmallRng::from_entropy();
                                    world
                                        .data
                                        .shops
                                        .buy(
                                            player,
                                            &shop,
                                            &item_name,
                                            quantity,
                                            &world.data.items,
                                            crate::inventory::source_local_day(),
                                            &mut rng,
                                        )
                                        .map_err(|error| error.0)
                                }
                                Err(reason) => Err(reason),
                            }
                        })
                    });
                    match outcome {
                        Ok(transaction) => {
                            record_shop_log(player, &transaction, true);
                            let bought_name = transaction.item_name.clone();
                            let bought_qty = transaction.quantity;
                            let is_treasury = shop_id.starts_with("cash/");
                            let cash_reward = transaction.currency == ShopCurrency::ItemGold;
                            if cash_reward {
                                // RecvBuyShopItem stores the spent premium currency in
                                // m_KillNum before loading the dated reward script.
                                // The selected script contains BuyItemAward(100,10,0).
                                player.source_cash_award_units =
                                    i32::try_from(transaction.total_price).unwrap_or(i32::MAX);
                                crate::task_ir::apply_source_buy_item_award(player, 100, 10, 0);
                            }
                            if is_treasury {
                                let told = xlqy3_shared::tr!(
                                    fmt "藏珍阁购入「{bought_name}×{bought_qty}」"
                                );
                                writer.push(Outgoing::v3_answer(true, told));
                            }
                            send!(writer, accepted_shop_result(transaction));
                            send!(writer, inventory_update(player));
                            if cash_reward {
                                send!(writer, attr_update_with(player, &job_world.data));
                                send!(writer, state_update_with(player, &job_world.data));
                            }
                        }
                        Err(reason) => send!(
                            writer,
                            rejected_shop_result(player, reason, &shop_id, &item_name, quantity)
                        ),
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::SellItem {
            shop_id,
            npc_id,
            bag_slot,
            quantity,
        } => {
            let outcome = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    if shop_id.is_empty() && npc_id.is_empty() {
                        let map_pk_mode = world.maps.get(&player.map).map(|map| map.pk_mode);
                        crate::shop::sell_inventory(
                            player,
                            map_pk_mode,
                            bag_slot,
                            quantity,
                            &world.data.items,
                        )
                        .map_err(|error| error.0)
                    } else {
                        match authorize_shop(&world, player, &shop_id, &npc_id) {
                            Ok((shop, _)) if shop.kind == ShopKind::Normal => {
                                crate::shop::sell(player, bag_slot, quantity, &world.data.items)
                                    .map(|mut transaction| {
                                        transaction.shop_id = shop.id;
                                        transaction
                                    })
                                    .map_err(|error| error.0)
                            }
                            Ok(_) => Err("normal-shop-required"),
                            Err(reason) => Err(reason),
                        }
                    }
                })
            })
            .await;
            match outcome {
                Ok(transaction) => {
                    world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |_, player| {
                            record_shop_log(player, &transaction, false);
                        })
                    })
                    .await;
                    send!(writer, accepted_shop_result(transaction));
                    send!(writer, inventory_update(player));
                }
                Err(reason) => send!(
                    writer,
                    rejected_shop_result(player, reason, &shop_id, "", quantity)
                ),
            }
        }
        C2sMsg::TransferStoreGold { amount } => {
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    match crate::shop::transfer_store_gold(player, amount) {
                        Ok(transaction) => {
                            send!(
                                writer,
                                currency_shop_result(player, "store-gold", transaction.transferred)
                            );
                            send!(writer, inventory_update(player));
                        }
                        Err(error) => send!(
                            writer,
                            rejected_shop_result(player, error.0, "", "store-gold", 0)
                        ),
                    };
                })
            })
            .await;
        }
        C2sMsg::DiscardGold { amount } => {
            match world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    crate::shop::discard_gold(player, amount)
                })
            })
            .await
            {
                Ok(transaction) => {
                    send!(
                        writer,
                        currency_shop_result(player, "discard-gold", transaction.transferred)
                    );
                    send!(writer, inventory_update(player));
                }
                Err(error) => send!(
                    writer,
                    rejected_shop_result(player, error.0, "", "discard-gold", 0)
                ),
            }
        }
        C2sMsg::ItemService {
            service,
            container,
            slot,
            all_items,
            shop_id: _,
            npc_id: _,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let kind = match service {
                        ItemService::Identify => ActionKind::Identify,
                        ItemService::Repair => ActionKind::Repair,
                        ItemService::Unspecified => ActionKind::Unspecified,
                    };
                    // Original CheckUpItem/RepairItem commands act on this player's
                    // owned inventory, not a shop catalogue or NPC. In XLQY 3.0,
                    // equipment repair is strictly 0-money pure-material repair!
                    if service == ItemService::Repair && !crate::v3_rules::is_money_repair_enabled()
                    {
                        let items_cat = std::sync::Arc::clone(&job_world.data);
                        let v3 = &mut job_world.v3;
                        match v3.material_repair_all_equipped_and_bag(player, &items_cat.items) {
                            Ok(msg) => {
                                writer.push(Outgoing::v3_answer(true, msg.clone()));
                                send!(
                                    writer,
                                    S2cMsg::Chat {
                                        channel: xlqy3_shared::chat_channel::SYSTEM,
                                        from: String::new(),
                                        to: String::new(),
                                        text: msg,
                                    }
                                );
                                send!(writer, inventory_update(player));
                                send!(writer, attr_update_with(player, &job_world.data));
                                send!(writer, state_update_with(player, &job_world.data));
                            }
                            Err(reason) => {
                                send!(
                                    writer,
                                    S2cMsg::Chat {
                                        channel: xlqy3_shared::chat_channel::SYSTEM,
                                        from: String::new(),
                                        to: String::new(),
                                        text: reason,
                                    }
                                );
                                send!(
                                    writer,
                                    rejected_player_action(
                                        player,
                                        kind,
                                        "",
                                        "",
                                        "insufficient-repair-materials"
                                    )
                                );
                            }
                        }
                        return Ok(());
                    }
                    let outcome = world_job::run_in(job_world, player, |world, job_player| {
                        world_job::with_player(world, job_player, |world, player| {
                            crate::item_services::apply(
                                player,
                                &world.data.items,
                                service,
                                container,
                                slot,
                                all_items,
                                crate::inventory::source_local_day(),
                            )
                        })
                    });
                    match outcome {
                        Ok(outcome) => {
                            if outcome.equipment_changed {
                                player_state_publications.push(PlayerStatePublication {
                                    player: player.clone(),
                                });
                            }
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    kind,
                                    ActionResultKind::Accepted,
                                    "",
                                    "",
                                    0,
                                    0,
                                    &outcome.item_name,
                                    u32::from(outcome.changed),
                                    &player.map,
                                    "",
                                )
                            );
                            send!(writer, inventory_update(player));
                            if outcome.equipment_changed {
                                send!(writer, attr_update_with(player, &job_world.data));
                                send!(writer, state_update_with(player, &job_world.data));
                            }
                        }
                        Err(reason) => {
                            send!(writer, rejected_player_action(player, kind, "", "", reason))
                        }
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::ItemCommand {
            discard_guard,
            command,
            container,
            slot,
            value,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let kind = match command {
                        ItemCommand::Bind => ActionKind::ItemBind,
                        ItemCommand::RenamePet => ActionKind::PetRename,
                        ItemCommand::ReleasePet => ActionKind::PetRelease,
                        ItemCommand::Lock | ItemCommand::Unlock => ActionKind::ItemLock,
                        ItemCommand::Destroy => ActionKind::ItemDiscard,
                        ItemCommand::Unspecified => ActionKind::Unspecified,
                    };
                    let mut destroyed_quantity = None;
                    let mut lock_removed = false;
                    let outcome = match command {
                        ItemCommand::Bind => {
                            let world = &mut *job_world;
                            crate::item_commands::bind_item(
                                player,
                                &world.data.items,
                                container,
                                slot,
                            )
                            .map(|item_name| (item_name, true, false))
                        }
                        ItemCommand::RenamePet => {
                            let world = &mut *job_world;
                            crate::item_commands::rename_pet(
                                player,
                                &world.data.items,
                                container,
                                slot,
                                &value,
                            )
                            .map(|item_name| (item_name, true, false))
                        }
                        ItemCommand::ReleasePet => {
                            let world = &mut *job_world;
                            crate::item_commands::release_pet(
                                player,
                                &world.data.items,
                                container,
                                slot,
                            )
                            .map(|item_name| (item_name, true, false))
                        }
                        // RecvLockItem: an empty password removes the lock for good.
                        ItemCommand::Lock if value.is_empty() => {
                            crate::item_commands::remove_lock_permanently(player).map(|()| {
                                lock_removed = true;
                                (String::new(), false, true)
                            })
                        }
                        ItemCommand::Lock => crate::item_commands::set_lock(player, true, &value)
                            .map(|()| (String::new(), false, true)),
                        ItemCommand::Destroy => {
                            let world = &mut *job_world;
                            crate::item_commands::destroy_from_menu(
                                discard_guard,
                                player,
                                &world.data.items,
                                container,
                                slot,
                                crate::inventory::source_local_day(),
                            )
                            .map(|(item_name, quantity)| {
                                destroyed_quantity = Some(quantity);
                                (item_name, true, false)
                            })
                        }
                        ItemCommand::Unlock => {
                            crate::item_commands::set_lock(player, false, &value)
                                .map(|()| (String::new(), false, true))
                        }
                        ItemCommand::Unspecified => Err("invalid-item-command"),
                    };
                    match outcome {
                        Ok((item_name, inventory_changed, lock_changed)) => {
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    kind,
                                    ActionResultKind::Accepted,
                                    "",
                                    "",
                                    0,
                                    0,
                                    &item_name,
                                    destroyed_quantity.map_or(u32::from(slot), u32::from),
                                    &player.map,
                                    "",
                                )
                            );
                            if inventory_changed {
                                send!(writer, inventory_update(player));
                            }
                            if matches!(command, ItemCommand::Bind) {
                                let effect =
                                    crate::item_commands::bind_effect_message(player, slot);
                                let world_guard = &mut *job_world;
                                if let Some(map) = world_guard.maps.get(&player.map) {
                                    map.broadcast(effect);
                                }
                            }
                            if lock_changed {
                                send!(writer, state_update_with(player, &job_world.data));
                            }
                            if lock_removed {
                                send!(
                                    writer,
                                    S2cMsg::Chat {
                                        channel: xlqy3_shared::chat_channel::SYSTEM,
                                        from: String::new(),
                                        to: String::new(),
                                        text: xlqy3_shared::tr!("装备锁定已经永久解除").into(),
                                    }
                                );
                            }
                        }
                        Err(reason) => {
                            send!(writer, rejected_player_action(player, kind, "", "", reason))
                        }
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::VendingCommand {
            command,
            target_id,
            slot,
            unit_price,
            advertisement,
        } => {
            Box::pin(vending_handlers::handle_vending_command(
                command,
                target_id,
                slot,
                unit_price,
                advertisement,
                player,
                world,
                writer,
                player_state_publications,
            ))
            .await?;
        }
        C2sMsg::CraftPrompt { action } => {
            Box::pin(craft_handlers::handle_craft_prompt(
                action, player, world, writer,
            ))
            .await?;
        }
        C2sMsg::Craft {
            discard_guard,
            action,
            recipe,
            quantity,
        } => {
            Box::pin(craft_handlers::handle_craft(
                discard_guard,
                action,
                recipe,
                quantity,
                player,
                world,
                writer,
                visibility,
                teleport_publications,
                session_teleport_publications,
                player_state_publications,
                task_dialogue_publications,
                task_world_publications,
                deleted_character_counts,
                active_character_names,
                task_database_actions,
            ))
            .await?;
        }
        _ => unreachable!("message routed to wrong handler module"),
    }
    Ok(())
}
