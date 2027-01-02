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
        C2sMsg::UseItem { container, slot } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    // Resolve correlation identity from the authoritative slot before
                    // any early return.  ItemUse is a slot-based wire command, so a
                    // rejection still needs to name the server-selected item; clients
                    // must not infer it from an earlier or later bag snapshot.
                    let selected_item_name = match container {
                        ItemContainer::Bag => Some(&player.inventory.bag),
                        ItemContainer::Quick => Some(&player.inventory.quick),
                        _ => None,
                    }
                    .and_then(|slots| slots.get(usize::from(slot)))
                    .and_then(Option::as_ref)
                    .map(|item| item.name.clone())
                    .unwrap_or_default();
                    if let Some((reason, text)) =
                        pk_guards::item_use_refusal(player, &selected_item_name)
                    {
                        if origin != CommandOrigin::Assistant {
                            send!(writer, xlqy3_shared::chat_channel::refusal(text));
                        }
                        send!(
                            writer,
                            player_action_result(
                                player,
                                ActionKind::ItemUse,
                                ActionResultKind::Rejected,
                                "",
                                "",
                                0,
                                0,
                                &selected_item_name,
                                0,
                                &player.map,
                                reason,
                            )
                        );
                        return Ok(());
                    }
                    if job_world.task_dialogues.contains_key(&player.name) {
                        send!(
                            writer,
                            player_action_result(
                                player,
                                ActionKind::ItemUse,
                                ActionResultKind::Rejected,
                                "",
                                "",
                                0,
                                0,
                                &selected_item_name,
                                0,
                                &player.map,
                                "script-running",
                            )
                        );
                        return Ok(());
                    }
                    // Permanent XLQY 3.0 interactive items (`秘境卷轴`, `天兽令`)
                    // open their native modal sheets directly without being consumed.
                    if selected_item_name == "秘境卷轴" || selected_item_name == "天兽令" {
                        let is_secret = selected_item_name == "秘境卷轴";
                        if is_secret && (player.dead || player.life <= 0) {
                            let msg = xlqy3_shared::tr!("死亡状态下无法使用秘境卷轴").to_string();
                            send!(
                                writer,
                                S2cMsg::Chat {
                                    channel: xlqy3_shared::chat_channel::SYSTEM,
                                    from: String::new(),
                                    to: String::new(),
                                    text: msg,
                                }
                            );
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    ActionKind::ItemUse,
                                    ActionResultKind::Rejected,
                                    "",
                                    "",
                                    0,
                                    0,
                                    &selected_item_name,
                                    0,
                                    &player.map,
                                    "dead",
                                )
                            );
                            return Ok(());
                        }
                        if is_secret && player.on_sale {
                            let msg = xlqy3_shared::tr!("摆摊状态下无法使用秘境卷轴").to_string();
                            send!(
                                writer,
                                S2cMsg::Chat {
                                    channel: xlqy3_shared::chat_channel::SYSTEM,
                                    from: String::new(),
                                    to: String::new(),
                                    text: msg,
                                }
                            );
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    ActionKind::ItemUse,
                                    ActionResultKind::Rejected,
                                    "",
                                    "",
                                    0,
                                    0,
                                    &selected_item_name,
                                    0,
                                    &player.map,
                                    "on-sale",
                                )
                            );
                            return Ok(());
                        }
                        send!(
                            writer,
                            player_action_result(
                                player,
                                ActionKind::ItemUse,
                                ActionResultKind::Accepted,
                                "",
                                "",
                                0,
                                0,
                                &selected_item_name,
                                0,
                                &player.map,
                                "",
                            )
                        );
                        writer.push(Outgoing::v3_sheet(if is_secret { 1 } else { 2 }));
                        return Ok(());
                    }
                    let outcome = world_job::run_in(job_world, player, |world, job_player| {
                        world_job::with_player(world, job_player, |world, player| {
                            crate::inventory::use_item(
                                player,
                                &world.data.items,
                                container,
                                slot,
                                crate::inventory::source_local_day(),
                            )
                        })
                    });
                    match outcome {
                        Ok(mut outcome) => {
                            if let Some(intent) = outcome.script.take() {
                                let item = &intent.selected_item.name;
                                if let Some(refusal) =
                                    crate::travel_scrolls::refusal(player, job_world, item)
                                {
                                    refuse_travel(player, writer, item, refusal);
                                } else if intent.delay_ticks > 0 {
                                    player.pending_item_use =
                                        Some(xlqy3_shared::models::PendingItemUse {
                                            container: intent.container,
                                            slot: intent.slot,
                                            expected_item: intent.selected_item.clone(),
                                            script_file: intent.script_file.clone(),
                                            ticks_remaining: intent.delay_ticks,
                                        });
                                    send!(
                                        writer,
                                        player_action_result(
                                            player,
                                            ActionKind::ItemUse,
                                            ActionResultKind::Accepted,
                                            "",
                                            "",
                                            0,
                                            0,
                                            &intent.selected_item.name,
                                            0,
                                            &player.map,
                                            "item-use-preparing",
                                        )
                                    );
                                } else {
                                    execute_source_item_use_in(
                                        intent,
                                        player,
                                        job_world,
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
                                    )?;
                                }
                                return Ok(());
                            }
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    ActionKind::ItemUse,
                                    ActionResultKind::Accepted,
                                    "",
                                    "",
                                    0,
                                    0,
                                    &outcome.item.name,
                                    u32::from(outcome.item.quantity),
                                    &player.map,
                                    "",
                                )
                            );
                            send!(
                                writer,
                                S2cMsg::Inventory {
                                    inv: player.inventory.clone(),
                                    gold: player.gold,
                                    store_gold: player.store_gold,
                                    item_gold: player.item_gold,
                                    cloth_appearance: player.cloth_appearance,
                                    weapon_appearance: player.weapon_appearance,
                                }
                            );
                            if crate::v3_rules::is_death_immunity_pill(&outcome.item.name) {
                                let now_ms = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map(|d| d.as_millis() as u64)
                                    .unwrap_or(0);
                                let rem = crate::v3_rules::format_remaining_duration_zh(
                                    crate::v3_rules::remaining_death_immunity_ms(player, now_ms),
                                );
                                let msg = if crate::v3_rules::can_use_death_immunity_on_map(&player.map) {
                                    xlqy3_shared::tr!(
                                        "已服用「{}」，获得 {} 免死护体效果（华中手打区不生效）",
                                        outcome.item.name,
                                        rem
                                    )
                                } else {
                                    xlqy3_shared::tr!(
                                        "已服用「{}」，获得 {} 免死护体效果（注意：当前位于华中手打区，本地图不生效）",
                                        outcome.item.name,
                                        rem
                                    )
                                };
                                send!(
                                    writer,
                                    S2cMsg::Chat {
                                        channel: xlqy3_shared::chat_channel::SYSTEM,
                                        from: String::new(),
                                        to: String::new(),
                                        text: msg,
                                    }
                                );
                                if let Some(unlocked) = job_world.unlock_title(
                                    player,
                                    "immortal_pill_taster",
                                    now_ms,
                                ) {
                                    send!(
                                        writer,
                                        S2cMsg::Chat {
                                            channel: xlqy3_shared::chat_channel::SYSTEM,
                                            from: String::new(),
                                            to: String::new(),
                                            text: xlqy3_shared::tr!(
                                                "【称号解锁】获得称号「{}」！被动属性已生效。",
                                                unlocked.title_name
                                            ),
                                        }
                                    );
                                    send!(writer, state_update_with(player, &job_world.data));
                                }
                            }
                        }
                        Err(error) => {
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    ActionKind::ItemUse,
                                    ActionResultKind::Rejected,
                                    "",
                                    "",
                                    0,
                                    0,
                                    &selected_item_name,
                                    0,
                                    &player.map,
                                    error.0,
                                )
                            );
                            if error.0 == "death-immunity-already-active" {
                                let now_ms = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map(|d| d.as_millis() as u64)
                                    .unwrap_or(0);
                                let rem = crate::v3_rules::format_remaining_duration_zh(
                                    crate::v3_rules::remaining_death_immunity_ms(player, now_ms),
                                );
                                send!(
                                    writer,
                                    xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!(
                                            "免死丹效果仍在生效中（剩余 {}），生效期间不可重复服用",
                                            rem
                                        ))
                                );
                            }
                        }
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::UseItemMany {
            container,
            slot,
            quantity,
        } => {
            // One turn, like every command: `item_batch::MAX_USES` keeps it short.
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    let selected_name = match container {
                        ItemContainer::Bag => Some(&player.inventory.bag),
                        ItemContainer::Quick => Some(&player.inventory.quick),
                        _ => None,
                    }
                    .and_then(|slots| slots.get(usize::from(slot)))
                    .and_then(Option::as_ref)
                    .map(|item| item.name.as_str())
                    .unwrap_or("");
                    if let Some((reason, text)) = pk_guards::item_use_refusal(player, selected_name)
                    {
                        if origin != CommandOrigin::Assistant {
                            send!(writer, xlqy3_shared::chat_channel::refusal(text));
                        }
                        send!(
                            writer,
                            rejected_player_action(player, ActionKind::ItemUse, "", "", reason)
                        );
                        return anyhow::Ok(());
                    }
                    let mut batch = item_batch::ItemBatch::new(container, slot, quantity);
                    batch.run_in(
                        player,
                        job_world,
                        visibility,
                        deleted_character_counts,
                        active_character_names,
                    )?;
                    batch.finish_in(
                        player,
                        writer,
                        teleport_publications,
                        session_teleport_publications,
                        player_state_publications,
                        task_dialogue_publications,
                        task_world_publications,
                        task_database_actions,
                    );
                    anyhow::Ok(())
                })
            })
            .await?;
        }
        C2sMsg::EquipmentUpgrade {
            action,
            target_template_id,
            mode,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let numen_before = player.numen;
                    for message in equipment_upgrade::handle_in(
                        player,
                        job_world,
                        action,
                        &target_template_id,
                        mode,
                    ) {
                        send!(writer, message);
                    }
                    if player.numen != numen_before {
                        send!(writer, state_update_with(player, &job_world.data));
                    }
                    writer.push(Outgoing::v3_state());
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::EquipmentRefine { action, lock_mask } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    for message in equipment_refine::handle_in(player, job_world, action, lock_mask)
                    {
                        send!(writer, message);
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::EquipmentInlay { action, stat } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    for message in equipment_inlay::handle_in(player, job_world, action, stat) {
                        send!(writer, message);
                    }
                    writer.push(Outgoing::v3_state());
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::EquipmentRecycle {
            action,
            class_mask,
            auto,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    for message in
                        equipment_recycle::handle_in(player, job_world, action, class_mask, auto)
                    {
                        send!(writer, message);
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::StoreBatch { deposit, picks } => {
            bag_handlers::handle_store_batch(deposit, &picks, player, world, writer).await;
        }
        C2sMsg::SortBag => {
            Box::pin(bag_handlers::handle_sort_bag(player, world, writer)).await?;
        }
        C2sMsg::MoveItem {
            from_container,
            from_slot,
            to_container,
            to_slot,
        } => {
            Box::pin(bag_handlers::handle_move_item(
                from_container,
                from_slot,
                to_container,
                to_slot,
                player,
                world,
                writer,
                player_state_publications,
            ))
            .await?;
        }
        C2sMsg::Equip { bag_slot } => {
            Box::pin(equip_handlers::handle_equip(
                bag_slot,
                player,
                world,
                writer,
                player_state_publications,
            ))
            .await?;
        }
        C2sMsg::Unequip { equip_slot } => {
            Box::pin(equip_handlers::handle_unequip(
                equip_slot,
                player,
                world,
                writer,
                player_state_publications,
            ))
            .await?;
        }
        C2sMsg::SplitItem {
            from_slot,
            quantity,
            to_slot,
        } => {
            Box::pin(bag_handlers::handle_split_item(
                from_slot, quantity, to_slot, player, world, writer,
            ))
            .await?;
        }
        C2sMsg::DropItem {
            bag_slot,
            quantity,
            discard_guard,
        } => {
            Box::pin(bag_handlers::handle_drop_item(
                bag_slot,
                quantity,
                discard_guard,
                player,
                world,
                writer,
            ))
            .await?;
        }
        C2sMsg::Pickup { drop_id } => {
            Box::pin(pickup_stat_handlers::handle_pickup(
                drop_id,
                origin,
                player,
                world,
                writer,
                floor_pickup_publications,
            ))
            .await?;
        }
        C2sMsg::AllocStat { stat, points } => {
            Box::pin(pickup_stat_handlers::handle_alloc_stat(
                stat,
                points,
                player,
                world,
                writer,
                player_state_publications,
            ))
            .await?;
        }
        C2sMsg::UsePortal { portal_id } => {
            Box::pin(portal_handlers::handle_use_portal(
                portal_id,
                player,
                world,
                writer,
                teleport_publications,
                session_teleport_publications,
            ))
            .await?;
        }
        C2sMsg::SetPortrait { portrait } => {
            // State.cpp wraps its two arrows across the selected 000..050
            // portraits before sending this source command. The Windows
            // server simply stores the supplied value and emits no reply.
            world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |_, player| {
                    player.portrait = portrait;
                })
            })
            .await;
        }
        _ => unreachable!("message routed to wrong handler module"),
    }
    Ok(())
}
