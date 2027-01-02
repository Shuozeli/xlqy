use super::*;

pub(super) fn direct_trade_blocks_client_command(msg: &xlqy3_shared::models::C2sMsg) -> bool {
    !matches!(
        msg,
        xlqy3_shared::models::C2sMsg::TradeCommand { .. }
            | xlqy3_shared::models::C2sMsg::Chat { .. }
            | xlqy3_shared::models::C2sMsg::Run { .. }
            | xlqy3_shared::models::C2sMsg::Move { .. }
            | xlqy3_shared::models::C2sMsg::Jump { .. }
            | xlqy3_shared::models::C2sMsg::Stand { .. }
            | xlqy3_shared::models::C2sMsg::Sit
            | xlqy3_shared::models::C2sMsg::TopTenRequest { .. }
            | xlqy3_shared::models::C2sMsg::FriendAdd { .. }
            | xlqy3_shared::models::C2sMsg::FriendRemove { .. }
            | xlqy3_shared::models::C2sMsg::FriendRelationSet { .. }
            | xlqy3_shared::models::C2sMsg::AssistantSnapshotRequest { .. }
            | xlqy3_shared::models::C2sMsg::AssistantStatisticsRefresh { .. }
            | xlqy3_shared::models::C2sMsg::AssistantStatisticsClear { .. }
            | xlqy3_shared::models::C2sMsg::AssistantStatisticsImport { .. }
            | xlqy3_shared::models::C2sMsg::Quit
    )
}

pub(super) async fn deliver_direct_trade_state(
    world: &SharedWorld,
    writer: &mut Out,
    session: &crate::direct_trade::DirectTradeSession,
    viewer: &str,
    reason: &str,
) -> Result<()> {
    world_job::on_world(world, |job_world| {
        deliver_direct_trade_state_in(&mut *job_world, writer, session, viewer, reason)
    })
    .await
}

/// [`deliver_direct_trade_state`] on the world itself (inside a world job).
pub(super) fn deliver_direct_trade_state_in(
    world: &mut crate::world::World,
    writer: &mut Out,
    session: &crate::direct_trade::DirectTradeSession,
    viewer: &str,
    reason: &str,
) -> Result<()> {
    let own = crate::direct_trade::state_message(session, viewer, reason)
        .ok_or_else(|| anyhow::anyhow!("direct-trade viewer is not a participant"))?;
    let (_, partner) = session
        .sides(&viewer.to_string())
        .ok_or_else(|| anyhow::anyhow!("direct-trade viewer is not a participant"))?;
    let partner_name = partner.id.clone();
    let partner_message = crate::direct_trade::state_message(session, &partner_name, reason)
        .ok_or_else(|| anyhow::anyhow!("direct-trade partner is not a participant"))?;
    let partner_sender = world.mailboxes.messages.address(&partner_name);

    send!(writer, own);
    if let Some(sender) = partner_sender {
        let _ = sender.send(partner_message);
    }
    Ok(())
}

pub(super) async fn send_direct_trade_reason(
    world: &SharedWorld,
    writer: &mut Out,
    viewer: &str,
    partner_hint: &str,
    reason: &str,
) -> Result<()> {
    world_job::on_world(world, |job_world| {
        send_direct_trade_reason_in(&mut *job_world, writer, viewer, partner_hint, reason)
    })
    .await
}

/// [`send_direct_trade_reason`] on the world itself (inside a world job).
pub(super) fn send_direct_trade_reason_in(
    world: &mut crate::world::World,
    writer: &mut Out,
    viewer: &str,
    partner_hint: &str,
    reason: &str,
) -> Result<()> {
    let session = world
        .direct_trades
        .find_by_player(&viewer.to_string())
        .cloned();
    if let Some(session) = session {
        // A refused command changes nothing for the partner; the reason is
        // the viewer's own system line, so only the viewer receives it.
        let own = crate::direct_trade::state_message(&session, viewer, reason)
            .ok_or_else(|| anyhow::anyhow!("direct-trade viewer is not a participant"))?;
        send!(writer, own);
        Ok(())
    } else {
        send!(
            writer,
            crate::direct_trade::terminal_message(partner_hint, false, reason)
        );
        world.show_next_request(RequestKind::Trade, viewer);
        Ok(())
    }
}

pub(super) async fn abort_direct_trade_session(
    world: &SharedWorld,
    writer: &mut Out,
    session_id: crate::direct_trade::DirectTradeId,
    viewer: &str,
    partner_hint: &str,
    reason: &str,
) -> Result<()> {
    world_job::on_world(world, |job_world| {
        abort_direct_trade_session_in(
            &mut *job_world,
            writer,
            session_id,
            viewer,
            partner_hint,
            reason,
        )
    })
    .await
}

/// [`abort_direct_trade_session`] on the world itself (inside a world job).
pub(super) fn abort_direct_trade_session_in(
    world: &mut crate::world::World,
    writer: &mut Out,
    session_id: crate::direct_trade::DirectTradeId,
    viewer: &str,
    partner_hint: &str,
    reason: &str,
) -> Result<()> {
    let viewer_key = viewer.to_string();
    let (partner_name, partner_sender) = {
        match world.direct_trades.session_id_for(&viewer_key) {
            Some(active_id) if active_id == session_id => {
                if let Some(session) = world.direct_trades.remove_session(session_id) {
                    let partner_name = session
                        .sides(&viewer_key)
                        .map(|(_, partner)| partner.id.clone())
                        .unwrap_or_else(|| partner_hint.to_string());
                    let sender = world.mailboxes.messages.address(&partner_name);
                    (partner_name, sender)
                } else {
                    (partner_hint.to_string(), None)
                }
            }
            _ => (partner_hint.to_string(), None),
        }
    };
    if let Some(sender) = partner_sender {
        let _ = sender.send(crate::direct_trade::terminal_message(viewer, false, reason));
    }
    send!(
        writer,
        crate::direct_trade::terminal_message(&partner_name, false, reason)
    );
    Ok(())
}

/// Both sides confirmed: exchange the offers and commit both rows (stage 3a:
/// in the world, holding the partner, without asking its owner).
pub(super) async fn finalize_direct_trade(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    session: crate::direct_trade::DirectTradeSession,
) -> Result<()> {
    let (_, partner_side) = session
        .sides(&player.name)
        .ok_or_else(|| anyhow::anyhow!("direct-trade initiator is not a participant"))?;
    let partner_name = partner_side.id.clone();
    let own_name = player.name.clone();
    let cause = Cause::with(Kind::Trade, &partner_name);
    world.lease().await.because_for(&own_name, cause);
    let abort = |reason| (session.id, own_name.clone(), partner_name.clone(), reason);
    // The partner side's checks, then the exchange on both characters and one
    // save of both, in one job.
    let traded = world_job::run(world, player, |world, name| {
        let Some(active) = world.direct_trades.get(session.id) else {
            return Err("trade-session-missing");
        };
        if !active.committing || !active.contains(&partner_name) {
            return Err("trade-session-not-ready");
        }
        if active.sides(&partner_name).is_none() {
            return Err("trade-session-mismatch");
        }
        let (Some(own), Some(partner)) = (
            world.online.get(name).cloned(),
            world.online.get(&partner_name).cloned(),
        ) else {
            return Err("partner-unavailable");
        };
        if world.process_player_account(&partner_name).is_none()
            || !world.storage_revisions.contains_key(&partner_name)
        {
            return Err("partner-unavailable");
        }
        let (mut left, mut right) = if session.left.id == own.name {
            (own, partner)
        } else {
            (partner, own)
        };
        crate::direct_trade::exchange(
            &mut left,
            &mut right,
            &session,
            &world.data.items,
            crate::inventory::source_local_day(),
        )
        .map_err(|error| error.0)?;
        let (own, partner) = if session.left.id == *name {
            (left, right)
        } else {
            (right, left)
        };
        world.direct_trades.remove_session(session.id);
        world.mailboxes.messages.post(
            &partner_name,
            crate::direct_trade::terminal_message(&own_name, true, "completed"),
        );
        world
            .mailboxes
            .messages
            .post(&partner_name, inventory_update(&partner));
        let mut rows = vec![world.rows_to_save(account, revision, &own)];
        world.online.insert(name.to_owned(), own);
        world.online.insert(partner_name.clone(), partner);
        rows.extend(world.changed_rows(&partner_name));
        world.save_together(rows);
        Ok(())
    })
    .await;
    if let Err(reason) = traded {
        let (id, own, partner, reason) = abort(reason);
        return abort_direct_trade_session(world, writer, id, &own, &partner, reason).await;
    }
    send!(
        writer,
        crate::direct_trade::terminal_message(&partner_name, true, "completed")
    );
    send!(writer, inventory_update(player));
    Ok(())
}

/// Return staged offers left in `m_TradeItem` by a trade that ended other
/// than by completion (see `direct_trade::restore_staged_offers_when_idle`).
pub(super) async fn restore_idle_staged_trade_offers(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            let writer = &mut job_out;
            restore_idle_staged_trade_offers_in(player, job_world, writer)
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

/// [`restore_idle_staged_trade_offers`] on the world itself (inside a world job).
pub(super) fn restore_idle_staged_trade_offers_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
) -> Result<()> {
    if player.inventory.trade.iter().all(Option::is_none) {
        return Ok(());
    }
    let moved = world_job::run_in(world, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            crate::direct_trade::restore_staged_offers_when_idle(
                player,
                &w.data.items,
                &w.direct_trades,
            )
        })
    });
    if moved > 0 {
        send!(writer, inventory_update(player));
    }
    Ok(())
}

/// After a refusal because the character may not trade yet: the rule and how
/// far it has come, as a system line (`crate::trading`).
pub(super) async fn explain_trade_lock(
    player: &PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    reason: &str,
) -> Result<()> {
    if reason != crate::trading::LOCKED {
        return Ok(());
    }
    let text = world_job::on_world(world, |world| world.trading.explain(player)).await;
    send!(
        writer,
        S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text,
        }
    );
    Ok(())
}

pub(super) async fn handle_direct_trade_command(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    command: xlqy3_shared::models::TradeCommand,
    target_id: String,
    partner_name: String,
    bag_slot: u16,
    offer_slot: u8,
    gold: u64,
) -> Result<()> {
    use xlqy3_shared::models::TradeCommand;

    // Trade commands bypass `handle_msg_inner`, so they must return a
    // finished trade's staged offers too before a new trade reuses the slots.
    restore_idle_staged_trade_offers(player, world, writer).await?;

    match command {
        TradeCommand::Request => {
            let requested = {
                let mut world = world.lease().await;
                let target = if !target_id.is_empty() {
                    world
                        .online
                        .values()
                        .find(|target| crate::world::player_entity_id(&target.name) == target_id)
                        .cloned()
                } else {
                    world.online.get(&partner_name).cloned()
                };
                let result = (|| -> std::result::Result<_, &'static str> {
                    let target = target.ok_or("trade-target-unavailable")?;
                    if target.name == player.name {
                        return Err("cannot-trade-with-self");
                    }
                    if let Some(reason) =
                        crate::trading::refusal(&world, player, Some(&target))
                    {
                        return Err(reason);
                    }
                    if player.on_sale || target.on_sale {
                        return Err("vending-player-cannot-trade");
                    }
                    if !world.owners.linked.contains_key(&target.name)
                        || world.owners.parked.contains_key(&target.name)
                    {
                        return Err("trade-target-unavailable");
                    }
                    if world.direct_trades.is_in_trade(&player.name)
                        || world.direct_trades.is_in_trade(&target.name)
                    {
                        return Err("trade-player-busy");
                    }
                    if !crate::direct_trade::players_are_near(player, &target) {
                        return Err("trade-target-too-far");
                    }
                    if target.blocked.iter().any(|blocked| blocked == &player.name) {
                        return Ok((target.name, None));
                    }
                    // One question at a time; several players may ask the same one.
                    if world
                        .pending_trade_requests
                        .waits_for_another(&player.name, &target.name)
                    {
                        return Err("trade-request-pending");
                    }
                    let sender = world
                        .mailboxes
                        .messages
                        .address(&target.name)
                        .ok_or("trade-target-unavailable")?;
                    if !world.open_request(RequestKind::Trade, &target.name, &player.name) {
                        return Err("trade-player-busy");
                    }
                    Ok((target.name, Some(sender)))
                })();
                if result.is_err() {
                    // The refusal empties the only place of an older client.
                    world.show_next_request(RequestKind::Trade, &player.name);
                }
                result
            };
            match requested {
                Ok((target_name, Some(sender))) => {
                    if sender
                        .send(S2cMsg::TradeInvitation {
                            requester_id: crate::world::player_entity_id(&player.name),
                            requester_name: player.name.clone(),
                        })
                        .is_err()
                    {
                        world
                            .lease()
                            .await
                            .pending_trade_requests
                            .close(&target_name, &player.name);
                        send!(
                            writer,
                            crate::direct_trade::terminal_message(
                                &target_name,
                                false,
                                "trade-target-unavailable"
                            )
                        );
                    }
                }
                Ok((_target_name, None)) => {}
                Err(reason) => {
                    send!(
                        writer,
                        crate::direct_trade::terminal_message(&partner_name, false, reason)
                    );
                    explain_trade_lock(player, world, writer, reason).await?;
                }
            }
            return Ok(());
        }
        TradeCommand::Accept => {
            let accepted = {
                let mut world = world.lease().await;
                let requester = partner_name.clone();
                let result = (|| -> std::result::Result<_, &'static str> {
                    // Only the player named, who is the one shown, never
                    // whoever asked later.
                    if !world.pending_trade_requests.has(&player.name, &requester) {
                        return Err("trade-invitation-missing");
                    }
                    let requester_player = world
                        .online
                        .get(&requester)
                        .cloned()
                        .ok_or("trade-target-unavailable")?;
                    if let Some(reason) =
                        crate::trading::refusal(&world, player, Some(&requester_player))
                    {
                        return Err(reason);
                    }
                    if player.on_sale || requester_player.on_sale {
                        return Err("vending-player-cannot-trade");
                    }
                    if !world.owners.linked.contains_key(&requester)
                        || world.owners.parked.contains_key(&requester)
                    {
                        return Err("trade-target-unavailable");
                    }
                    if world.direct_trades.is_in_trade(&player.name)
                        || world.direct_trades.is_in_trade(&requester)
                    {
                        return Err("trade-player-busy");
                    }
                    let trade_id = crate::direct_trade::open(&mut world, &player.name, &requester)?;
                    let session = world
                        .direct_trades
                        .get(trade_id)
                        .cloned()
                        .ok_or("trade-session-missing")?;
                    Ok(session)
                })();
                if result.is_err() {
                    world
                        .pending_trade_requests
                        .close(&player.name, &requester);
                    world.show_next_request(RequestKind::Trade, &player.name);
                }
                result
            };
            match accepted {
                Ok(session) => {
                    deliver_direct_trade_state(world, writer, &session, &player.name, "accepted")
                        .await?;
                }
                Err(reason) => {
                    send!(
                        writer,
                        crate::direct_trade::terminal_message(&partner_name, false, reason)
                    );
                    explain_trade_lock(player, world, writer, reason).await?;
                }
            }
            return Ok(());
        }
        TradeCommand::Decline => {
            let (requester, requester_sender) = {
                // A world job (stage 3a-5, `session::world_job`).
                let job_result = world_job::on_world(world, |job_world| {
                    let world = &mut *job_world;
                    let requester = world
                        .pending_trade_requests
                        .close(&player.name, &partner_name)
                        .then(|| partner_name.clone());
                    world.show_next_request(RequestKind::Trade, &player.name);
                    let sender = requester
                        .as_ref()
                        .and_then(|requester| world.mailboxes.messages.address(requester));
                    (requester, sender)
                })
                .await;
                job_result
            };
            let Some(requester) = requester else {
                send!(
                    writer,
                    crate::direct_trade::terminal_message(
                        &partner_name,
                        false,
                        "trade-invitation-missing"
                    )
                );
                return Ok(());
            };
            if let Some(sender) = requester_sender {
                let _ = sender.send(crate::direct_trade::terminal_message(
                    &player.name,
                    false,
                    "declined",
                ));
                world
                    .lease()
                    .await
                    .show_next_request(RequestKind::Trade, &requester);
            }
            // Only the requester is told "%s拒绝与你交易" (GameMain.cpp:11698);
            // the decliner's own window just closes.
            send!(
                writer,
                crate::direct_trade::terminal_message(&requester, false, "invitation-declined")
            );
            return Ok(());
        }
        TradeCommand::Cancel => {
            let (session_id, pending_partners) = {
                let mut world = world.lease().await;
                let session_id = world.direct_trades.session_id_for(&player.name);
                let mut pending_partners = Vec::new();
                if session_id.is_none() {
                    for (target, requester) in world.pending_trade_requests.forget(&player.name) {
                        let pending_partner = if target == player.name {
                            requester
                        } else {
                            target
                        };
                        crate::direct_trade::end_request(
                            &world,
                            &pending_partner,
                            &player.name,
                            "cancelled",
                        );
                        pending_partners.push(pending_partner);
                    }
                }
                (session_id, pending_partners)
            };
            if let Some(session_id) = session_id {
                abort_direct_trade_session(
                    world,
                    writer,
                    session_id,
                    &player.name,
                    &partner_name,
                    "cancelled",
                )
                .await?;
                // The canceller's terminal state is written directly, not
                // queued, so return its staged offers here; the partner's are
                // returned when its queued terminal state is delivered.
                return restore_idle_staged_trade_offers(player, world, writer).await;
            }
            for pending_partner in &pending_partners {
                send!(
                    writer,
                    crate::direct_trade::terminal_message(pending_partner, false, "cancelled")
                );
            }
            if !pending_partners.is_empty() {
                return Ok(());
            }
            send!(
                writer,
                crate::direct_trade::terminal_message(
                    &partner_name,
                    false,
                    "trade-session-missing"
                )
            );
            return Ok(());
        }
        _ => {}
    }

    // Source RecvTradeAdd moves the item out of the bag into m_TradeItem, so
    // it cannot be moved, used or sold while it is on offer. It is staged
    // here and unstaged again if the trade refuses the offer.
    let staged = if command == TradeCommand::AddItem {
        // A world job (stage 3a, `session::world_job`).
        let job_result = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                let world = &mut *job_world;
                {
                    Some(crate::direct_trade::stage_offer(
                        player,
                        bag_slot,
                        offer_slot,
                        &world.data.items,
                        crate::inventory::source_local_day(),
                    ))
                }
            })
        })
        .await;
        job_result
    } else {
        None
    };
    let stage_error = match &staged {
        Some(Err(error)) => Some(error.0),
        _ => None,
    };
    let offered_item = staged
        .as_ref()
        .and_then(|result| result.as_ref().ok().cloned());
    let update = {
        let mut world = world.lease().await;
        (|| -> std::result::Result<(crate::direct_trade::DirectTradeSession, bool), &'static str> {
            let session_id = world
                .direct_trades
                .session_id_for(&player.name)
                .ok_or("trade-session-missing")?;
            if let Some(item) = offered_item.as_ref() {
                crate::direct_trade::validate_offer_item(
                    item,
                    &world.data.items,
                    crate::inventory::source_local_day(),
                )
                .map_err(|error| error.0)?;
            }
            let (snapshot, finalize, partner_name) = {
                let session = world
                    .direct_trades
                    .get_mut(session_id)
                    .ok_or("trade-session-missing")?;
                if session.committing {
                    return Err("trade-commit-in-progress");
                }
                let (own, partner) = session
                    .sides_mut(&player.name)
                    .ok_or("trade-session-mismatch")?;
                let mut finalize = false;
                match command {
                    TradeCommand::AddItem => {
                        if own.locked {
                            return Err("trade-side-locked");
                        }
                        if let Some(error) = stage_error {
                            return Err(error);
                        }
                        let index = usize::from(offer_slot);
                        if index >= crate::direct_trade::SOURCE_TRADE_SLOTS {
                            return Err("trade-offer-slot-out-of-range");
                        }
                        if own.offers[index].is_some() {
                            return Err("trade-offer-slot-occupied");
                        }
                        let item = offered_item
                            .clone()
                            .ok_or("trade-bag-slot-empty")?;
                        let duplicate = own.offers.iter().flatten().any(|existing| {
                            if item.source_instance_id != 0 {
                                existing.source_instance_id == item.source_instance_id
                            } else {
                                existing == &item
                            }
                        });
                        if duplicate {
                            return Err("duplicate-offer-item");
                        }
                        own.offers[index] = Some(item);
                        own.confirmed = false;
                        partner.locked = false;
                        partner.confirmed = false;
                    }
                    TradeCommand::RemoveItem => {
                        if own.locked {
                            return Err("trade-side-locked");
                        }
                        let index = usize::from(offer_slot);
                        if index >= crate::direct_trade::SOURCE_TRADE_SLOTS {
                            return Err("trade-offer-slot-out-of-range");
                        }
                        if own.offers[index].take().is_none() {
                            return Err("trade-offer-slot-empty");
                        }
                        own.confirmed = false;
                        partner.locked = false;
                        partner.confirmed = false;
                    }
                    TradeCommand::SetGold => {
                        if own.locked {
                            return Err("trade-side-locked");
                        }
                        if gold > crate::direct_trade::SOURCE_TRADE_GOLD_MAX {
                            return Err("trade-gold-too-large");
                        }
                        if gold > player.gold {
                            return Err("insufficient-trade-gold");
                        }
                        if own.currency != gold {
                            own.currency = gold;
                            own.confirmed = false;
                            partner.locked = false;
                            partner.confirmed = false;
                        }
                    }
                    TradeCommand::Lock => {
                        if player.level < crate::direct_trade::SOURCE_TRADE_MIN_LEVEL {
                            return Err("trade-level-too-low");
                        }
                        if player.item_lock {
                            return Err("item-lock-active");
                        }
                        own.locked = true;
                        own.confirmed = false;
                        partner.confirmed = false;
                    }
                    TradeCommand::Unlock => {
                        own.locked = false;
                        own.confirmed = false;
                        partner.confirmed = false;
                    }
                    TradeCommand::Confirm => {
                        if player.item_lock {
                            return Err("item-lock-active");
                        }
                        if !own.locked || !partner.locked {
                            return Err("trade-not-locked");
                        }
                        own.confirmed = true;
                        finalize = partner.confirmed;
                    }
                    TradeCommand::Unspecified
                    | TradeCommand::Request
                    | TradeCommand::Accept
                    | TradeCommand::Decline
                    | TradeCommand::Cancel => return Err("invalid-trade-command"),
                }
                let partner_name = partner.id.clone();
                if finalize {
                    session.committing = true;
                }
                (session.clone(), finalize, partner_name)
            };
            if finalize && !world.mailboxes.has_owner(&partner_name) {
                return Err("partner-unavailable");
            }
            Ok((snapshot, finalize))
        })()
    };
    let (session, finalize) = match update {
        Ok(update) => update,
        Err(reason) => {
            if offered_item.is_some() {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |world, player| {
                        let _ = crate::direct_trade::unstage_offer(
                            player,
                            offer_slot,
                            &world.data.items,
                        );
                    })
                })
                .await;
                send!(writer, inventory_update(player));
            }
            return send_direct_trade_reason(world, writer, &player.name, &partner_name, reason)
                .await;
        }
    };
    if command == TradeCommand::RemoveItem {
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |world, player| {
                let _ = crate::direct_trade::unstage_offer(player, offer_slot, &world.data.items);
            })
        })
        .await;
    }
    if matches!(command, TradeCommand::AddItem | TradeCommand::RemoveItem) {
        send!(writer, inventory_update(player));
    }
    deliver_direct_trade_state(
        world,
        writer,
        &session,
        &player.name,
        if finalize { "committing" } else { "" },
    )
    .await?;
    if finalize {
        return finalize_direct_trade(account, revision, player, world, writer, session).await;
    }
    Ok(())
}

