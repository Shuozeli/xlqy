//! Production WebSocket E2E for uncapped single-attribute gem inlay and
//! batch equipment recycle (2026-11-21).
use super::support::{ProductionClient, ProductionServer};
use anyhow::{anyhow, ensure, Result};
use std::time::Duration;
use xlqy3_shared::equipment_inlay::{EquipmentInlayAction, EquipmentInlayReject};
use xlqy3_shared::equipment_progression::InlayStat;
use xlqy3_shared::equipment_recycle::EquipmentRecycleAction;
use xlqy3_shared::models::{ActionResultKind, C2sMsg, Inventory, ItemContainer, S2cMsg};

const ACCOUNT: &str = "inlay-recycle-e2e";
const PASSWORD: &str = "inlay-recycle-pass";
const CHARACTER: &str = "镶嵌回收";

async fn receive_until<T>(
    client: &mut ProductionClient,
    inv: &mut Inventory,
    mut pred: impl FnMut(&S2cMsg) -> Option<T>,
) -> Result<T> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while tokio::time::Instant::now() < deadline {
        let msg = client.receive().await?;
        if let S2cMsg::Inventory { inv: updated, .. } = &msg {
            *inv = updated.clone();
        }
        if let Some(found) = pred(&msg) {
            return Ok(found);
        }
    }
    Err(anyhow!("timed out waiting for expected S2C message"))
}

#[tokio::test]
async fn production_e2e_inlay_preview_and_recycle_protection() -> Result<()> {
    let server = ProductionServer::spawn().await?;
    let mut client = server.connect().await?;
    let mut inv = Inventory::default();

    // Login and create character (enters world immediately).
    client
        .send(C2sMsg::Login {
            account: ACCOUNT.into(),
            password: PASSWORD.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .await?;
    let _ = receive_until(&mut client, &mut inv, |m| {
        matches!(m, S2cMsg::LoginOk { .. }).then_some(())
    })
    .await?;

    client
        .send(C2sMsg::CreateChar {
            name: CHARACTER.into(),
            gender: 0,
            portrait: 0,
            profession: 0,
        })
        .await?;
    let _ = receive_until(&mut client, &mut inv, |m| {
        matches!(m, S2cMsg::CreateCharResult { ok: true, .. }).then_some(())
    })
    .await?;

    let _ = receive_until(&mut client, &mut inv, |m| {
        matches!(m, S2cMsg::Inventory { inv, .. } if inv.bag.iter().any(Option::is_some))
            .then_some(())
    })
    .await?;

    // Open 新手大礼包 to get bound 仙器 equipment & mount.
    let pack_slot = inv
        .bag
        .iter()
        .position(|s| s.as_ref().is_some_and(|i| i.name == "新手大礼包"))
        .ok_or_else(|| anyhow!("missing 新手大礼包"))? as u8;
    client
        .send(C2sMsg::UseItem {
            container: ItemContainer::Bag,
            slot: pack_slot,
        })
        .await?;
    let _ = receive_until(&mut client, &mut inv, |m| match m {
        S2cMsg::ActionResult {
            result: ActionResultKind::Accepted,
            ..
        } => Some(()),
        _ => None,
    })
    .await?;
    while !inv.bag.iter().flatten().any(|i| i.name == "闪电刀") {
        let msg = client.receive().await?;
        if let S2cMsg::Inventory { inv: updated, .. } = msg {
            inv = updated;
        }
    }

    // 1. Equipment Recycle E2E: bound starter 仙器 items must be protected (0 recyclable).
    client
        .send(C2sMsg::EquipmentRecycle {
            action: EquipmentRecycleAction::Preview,
            class_mask: 0b1111,
            auto: Default::default(),
        })
        .await?;
    let recycle_preview = receive_until(&mut client, &mut inv, |m| match m {
        S2cMsg::EquipmentRecycleState(state) => Some(state.clone()),
        _ => None,
    })
    .await?;
    ensure!(
        recycle_preview.preview_items == 0,
        "bound starter items must be protected"
    );
    ensure!(
        (
            recycle_preview.enhance_cap,
            recycle_preview.refine_cap,
            recycle_preview.inlay_cap
        ) == (2, 1, 1),
        "unexpected daily recycle caps: {recycle_preview:?}"
    );

    // 2. Move 闪电刀 into craft bar and verify EquipmentInlay Preview + GemShort reject.
    let weapon_slot = inv
        .bag
        .iter()
        .position(|s| s.as_ref().is_some_and(|i| i.name == "闪电刀"))
        .ok_or_else(|| anyhow!("missing 闪电刀"))? as u8;
    client
        .send(C2sMsg::MoveItem {
            from_container: ItemContainer::Bag,
            from_slot: weapon_slot,
            to_container: ItemContainer::Craft,
            to_slot: 0,
        })
        .await?;
    let _ = receive_until(&mut client, &mut inv, |m| {
        matches!(m, S2cMsg::Inventory { inv, .. } if inv.craft[0].as_ref().is_some_and(|i| i.name == "闪电刀"))
            .then_some(())
    })
    .await?;

    client
        .send(C2sMsg::EquipmentInlay {
            action: EquipmentInlayAction::Preview,
            stat: None,
        })
        .await?;
    let inlay_preview = receive_until(&mut client, &mut inv, |m| match m {
        S2cMsg::EquipmentInlayState(state) => Some(state.clone()),
        _ => None,
    })
    .await?;
    ensure!(inlay_preview.reject == EquipmentInlayReject::None);
    ensure!(inlay_preview.item_name == "闪电刀");
    ensure!(inlay_preview.rows.len() == 19);
    let life_row = inlay_preview
        .rows
        .iter()
        .find(|r| r.stat == InlayStat::Life)
        .ok_or_else(|| anyhow!("missing Life row"))?;
    ensure!((life_row.next_cost, life_row.next_bonus) == (1, 100));

    // Attempt to inlay without gems -> rejected with GemShort.
    client
        .send(C2sMsg::EquipmentInlay {
            action: EquipmentInlayAction::Inlay,
            stat: Some(InlayStat::Life),
        })
        .await?;
    let inlay_reject = receive_until(&mut client, &mut inv, |m| match m {
        S2cMsg::EquipmentInlayState(state) => Some(state.clone()),
        _ => None,
    })
    .await?;
    ensure!(inlay_reject.reject == EquipmentInlayReject::GemShort);

    Ok(())
}
