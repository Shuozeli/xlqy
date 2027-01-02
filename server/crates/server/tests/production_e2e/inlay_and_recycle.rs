//! Production WebSocket E2E for uncapped single-attribute gem inlay and
//! batch equipment recycle (2026-11-21).
use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{anyhow, ensure, Result};
use std::time::Duration;
use xlqy3_shared::equipment_inlay::{EquipmentInlayAction, EquipmentInlayReject};
use xlqy3_shared::equipment_progression::InlayStat;
use xlqy3_shared::equipment_recycle::EquipmentRecycleAction;
use xlqy3_shared::models::{
    C2sMsg, Inventory, ItemContainer, S2cMsg,
};

const WORLD: &str = r#"{
  "format": "xlqy-test-world",
  "id": "equipment/inlay-and-recycle",
  "random_seed": 261121,
  "clock": { "kind": "system" },
  "accounts": [
    {
      "id": "inlay-recycle-e2e",
      "password": { "kind": "test-default" },
      "characters": [
        {
          "id": "inlay-recycle-player",
          "name": "镶嵌回收",
          "archetype": "fresh-character",
          "profession": "buddhist",
          "gender": "male",
          "level": 60,
          "ascension": 1,
          "currencies": { "gold": 100000 },
          "location": { "map": "杭州城", "x": 8142, "y": 7777 },
          "bag": [
            {
              "slot": 0,
              "item": "闪电刀",
              "bound": true,
              "quality": 3,
              "item_class": 3
            }
          ]
        }
      ]
    }
  ]
}"#;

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
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let mut client = server.login("inlay-recycle-player").await?;
    let mut inv = Inventory::default();

    let _ = receive_until(&mut client, &mut inv, |m| {
        matches!(m, S2cMsg::Inventory { inv, .. } if inv.bag.iter().flatten().any(|i| i.name == "闪电刀"))
            .then_some(())
    })
    .await?;

    // 1. Equipment Recycle E2E: bound 仙器 items must be protected (0 recyclable).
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
    ensure!(recycle_preview.preview_items == 0, "bound starter items must be protected");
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
        .ok_or_else(|| anyhow!("missing 闪电刀"))? as u16;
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
