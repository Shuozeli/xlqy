//! Atomic two-player stall purchase handler (with single-DB V3 equip transfer)
//! extracted out of `session.rs`.

use std::time::Duration;

use anyhow::Result;
use xlqy3_shared::models::{PlayerState, S2cMsg, VendingCommand};

use super::{inventory_update, vending_result, world_job, Out, Outgoing};
use crate::db;
use crate::world::SharedWorld;

/// How long a buyer waits for the seller's in-flight command to finish
/// (the old proposal round trip's limit).
pub(super) const VENDING_SELLER_WAIT: Duration = Duration::from_secs(5);

#[allow(clippy::too_many_arguments)]
pub(super) async fn handle_vending_purchase(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    seller_id: String,
    slot: u8,
    quantity: u16,
    expected_unit_price: u64,
) -> Result<()> {
    if player.on_sale {
        writer.push(Outgoing::Message(vending_result(
            player,
            VendingCommand::Buy,
            false,
            "buyer-is-vending",
            &seller_id,
            slot,
            "",
            quantity,
            expected_unit_price,
            0,
        )));
        return Ok(());
    }
    let failed = |player: &PlayerState, reason: &str| {
        vending_result(
            player,
            VendingCommand::Buy,
            false,
            reason,
            &seller_id,
            slot,
            "",
            quantity,
            expected_unit_price,
            0,
        )
    };
    let seller_name = world_job::on_world(world, |world| {
        world
            .online
            .values()
            .find(|seller| crate::world::player_entity_id(&seller.name) == seller_id)
            .filter(|seller| world.mailboxes.has_owner(&seller.name))
            .map(|seller| seller.name.clone())
    })
    .await;
    let Some(seller_name) = seller_name else {
        writer.push(Outgoing::Message(failed(player, "seller-unavailable")));
        return Ok(());
    };
    let Ok(_hold) = tokio::time::timeout(
        VENDING_SELLER_WAIT,
        world_job::storage::gate_keys(world, vec![seller_name.clone()]),
    )
    .await
    else {
        writer.push(Outgoing::Message(failed(player, "seller-unavailable")));
        return Ok(());
    };
    let planned = world_job::run(world, player, |world, name| {
        let mut buyer = world.online.get(name)?.clone();
        let mut seller = world.online.get(&seller_name)?.clone();
        let seller_account = world.process_player_account(&seller_name)?.to_owned();
        let seller_revision = world.storage_revisions.get(&seller_name).copied()?;
        let now_ms = world.simulation_clock.unix_time_ms();
        Some(
            crate::vending::purchase(
                &mut buyer,
                &mut seller,
                slot,
                quantity,
                expected_unit_price,
                &world.data.items,
                crate::inventory::source_local_day(),
            )
            .map(|outcome| {
                // Strip the V3 equip proxy from buyer.inventory.bag BEFORE the
                // atomic SQLite commit and prepare updated (buyer_v3, seller_v3)
                // records to commit inside the EXACT SAME SQLite transaction.
                let v3_pair = if outcome.purchased_item_uid != 0 {
                    world.v3.lock().plan_stalled_equip_sale(
                        &mut buyer,
                        &seller,
                        outcome.purchased_item_uid,
                    )
                } else {
                    None
                };
                (
                    buyer,
                    seller,
                    seller_account,
                    seller_revision,
                    outcome,
                    v3_pair,
                    now_ms,
                )
            }),
        )
    })
    .await;
    let (buyer, seller, seller_account, seller_revision, outcome, v3_pair, v3_now_ms) =
        match planned {
            None => {
                writer.push(Outgoing::Message(failed(player, "seller-unavailable")));
                return Ok(());
            }
            Some(Err(error)) => {
                writer.push(Outgoing::Message(failed(player, error.0)));
                return Ok(());
            }
            Some(Ok(planned)) => planned,
        };
    let saved = {
        let (storage_url, account, expected, buyer_row, seller_row, v3_commit_pair) = (
            storage_url.to_owned(),
            account.to_owned(),
            *revision,
            buyer.clone(),
            seller.clone(),
            v3_pair.clone(),
        );
        world_job::storage::write(world, move || {
            if let Some((buyer_v3, seller_v3)) = v3_commit_pair.as_ref() {
                db::save_two_players_and_v3_if_revisions(
                    &storage_url,
                    &account,
                    expected,
                    &buyer_row,
                    &seller_account,
                    seller_revision,
                    &seller_row,
                    &[buyer_v3, seller_v3],
                    v3_now_ms,
                )
            } else {
                db::save_two_players_if_revisions(
                    &storage_url,
                    &account,
                    expected,
                    &buyer_row,
                    &seller_account,
                    seller_revision,
                    &seller_row,
                )
            }
        })
        .await
    };
    let (buyer_revision, seller_revision) = match saved {
        Ok(revisions) => revisions,
        Err(error) => {
            tracing::warn!(buyer = %player.name, seller = %seller_id, "vending CAS rejected: {error}");
            writer.push(Outgoing::Message(failed(player, "concurrent-vending-update")));
            return Ok(());
        }
    };
    let buyer_name = player.name.clone();
    let mut buyer_v3_state_push: Option<Vec<u8>> = None;
    let mut buyer_after_v3: Option<PlayerState> = None;
    world_job::run(world, player, |world, name| {
        let buyer_updated = buyer;
        let mut seller_updated = seller.clone();
        let now_ms = world.simulation_clock.unix_time_ms();
        let v3_transferred = if let Some((buyer_v3, seller_v3)) = v3_pair {
            world.v3.lock().apply_committed_stalled_equip_sale(buyer_v3, seller_v3);
            true
        } else {
            false
        };
        if v3_transferred {
            let buyer_st = world.v3.lock().build_wire_state(
                &buyer_updated,
                now_ms,
                true,
                xlqy3_shared::tr!(
                    "已购入「{}」，已自动收入无限装备背包（词条与附魔完整保留）",
                    outcome.item_name
                ),
            );
            buyer_v3_state_push = Some(xlqy3_shared::v3::codec::encode_state_frame(&buyer_st));
            buyer_after_v3 = Some(buyer_updated.clone());
        }
        world.online.insert(name.to_owned(), buyer_updated);
        if world.online.contains_key(&seller_name) {
            let unlocked = world
                .v3
                .lock()
                .record_stall_sale(&mut seller_updated, outcome.total_price, now_ms);
            world.online.insert(seller_name.clone(), seller_updated.clone());
            world
                .storage_revisions
                .insert(seller_name.clone(), seller_revision);
            let mut sold = vending_result(
                &seller_updated,
                VendingCommand::Buy,
                true,
                "",
                &crate::world::player_entity_id(&seller_name),
                slot,
                &outcome.item_name,
                outcome.quantity,
                outcome.unit_price,
                outcome.total_price,
            );
            if let S2cMsg::VendingResult {
                buyer_name: named, ..
            } = &mut sold
            {
                *named = buyer_name;
            }
            world.mailboxes.messages.post(&seller_name, sold);
            world
                .mailboxes
                .messages
                .post(&seller_name, inventory_update(&seller_updated));
            if v3_transferred {
                let seller_st = world.v3.lock().build_wire_state(
                    &seller_updated,
                    now_ms,
                    true,
                    xlqy3_shared::tr!(
                        "摊位售出「{}」，0%税全额入账 {} 钱",
                        outcome.item_name,
                        xlqy3_shared::v3::currency::format_money_zh(outcome.total_price)
                    ),
                );
                world.mailboxes.messages.post(
                    &seller_name,
                    S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text: seller_st.message.clone(),
                    },
                );
            }
            if !unlocked.is_empty() {
                let names: Vec<&str> = unlocked.iter().map(|u| u.title_name.as_str()).collect();
                world.mailboxes.messages.post(
                    &seller_name,
                    S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text: xlqy3_shared::tr!(
                            "【称号解锁】获得称号「{}」！被动属性已生效，可在称号图鉴中自由佩戴。",
                            names.join("、")
                        ),
                    },
                );
            }
        }
    })
    .await;
    if let Some(updated) = buyer_after_v3 {
        *player = updated;
    }
    *revision = buyer_revision;
    writer.push(Outgoing::Message(vending_result(
        player,
        VendingCommand::Buy,
        true,
        "",
        &seller_id,
        slot,
        &outcome.item_name,
        outcome.quantity,
        outcome.unit_price,
        outcome.total_price,
    )));
    writer.push(Outgoing::Message(inventory_update(player)));
    if let Some(frame) = buyer_v3_state_push {
        writer.push(Outgoing::Encoded(frame));
    }
    Ok(())
}
