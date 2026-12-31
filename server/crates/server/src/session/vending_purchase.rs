//! Atomic two-player stall purchase handler (with single-DB V3 equip transfer)
//! extracted out of `session.rs`.

use anyhow::Result;
use xlqy3_shared::item_ledger::{Cause, Kind};
use xlqy3_shared::models::{PlayerState, S2cMsg, VendingCommand};

use super::{inventory_update, vending_result, world_job, Out, Outgoing};
use crate::world::SharedWorld;

#[allow(clippy::too_many_arguments)]
pub(super) async fn handle_vending_purchase(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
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
    let buyer_name = player.name.clone();
    let cause = Cause::with(Kind::Stall, &seller_name);
    world.lease().await.because_for(&buyer_name, cause);
    let mut buyer_told: Option<String> = None;
    let mut buyer_after_v3: Option<PlayerState> = None;
    // One job: the purchase, both characters and one save of both.
    let bought = world_job::run(world, player, |world, name| {
        let unavailable = crate::vending::VendingError("seller-unavailable");
        let mut buyer_updated = world.online.get(name).cloned().ok_or(unavailable)?;
        let mut seller_updated = world.online.get(&seller_name).cloned().ok_or(unavailable)?;
        if world.process_player_account(&seller_name).is_none()
            || !world.storage_revisions.contains_key(&seller_name)
        {
            return Err(unavailable);
        }
        if let Some(reason) =
            crate::trading::refusal(world, &buyer_updated, Some(&seller_updated))
        {
            return Err(crate::vending::VendingError(reason));
        }
        let now_ms = world.simulation_clock.unix_time_ms();
        let outcome = crate::vending::purchase(
            &mut buyer_updated,
            &mut seller_updated,
            slot,
            quantity,
            expected_unit_price,
            &world.data.items,
            crate::inventory::source_local_day(),
        )?;
        let v3_transferred = outcome.purchased_item_uid != 0
            && world.v3.transfer_stalled_equip(
                &mut buyer_updated,
                &seller_updated,
                outcome.purchased_item_uid,
            );
        if v3_transferred {
            buyer_told = Some(xlqy3_shared::tr!(
                "已购入「{}」，已自动收入无限装备背包（词条与附魔完整保留）",
                outcome.item_name
            ));
            buyer_after_v3 = Some(buyer_updated.clone());
        }
        let mut rows = vec![world.rows_to_save(account, revision, &buyer_updated)];
        world.online.insert(name.to_owned(), buyer_updated);
        {
            let unlocked =
                world
                    .v3
                    .record_stall_sale(&mut seller_updated, outcome.total_price, now_ms);
            world
                .online
                .insert(seller_name.clone(), seller_updated.clone());
            rows.extend(world.changed_rows(&seller_name));
            world.save_together(rows);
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
                world.mailboxes.messages.post(
                    &seller_name,
                    S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text: xlqy3_shared::tr!(
                            "摊位售出「{}」，0%税全额入账 {} 钱",
                            outcome.item_name,
                            xlqy3_shared::v3::currency::format_money_zh(outcome.total_price)
                        ),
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
        Ok(outcome)
    })
    .await;
    let outcome = match bought {
        Ok(outcome) => outcome,
        Err(crate::vending::VendingError(reason)) => {
            writer.push(Outgoing::Message(failed(player, reason)));
            return super::explain_trade_lock(player, world, writer, reason).await;
        }
    };
    if let Some(updated) = buyer_after_v3 {
        *player = updated;
    }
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
    if let Some(told) = buyer_told {
        writer.push(Outgoing::v3_answer(true, told));
    }
    Ok(())
}
