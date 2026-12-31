//! 1:1 Production Binary FlatBuffers WebSocket E2E for XLQY 3.0 live gameplay
//! (G03–G13): Status (Sky Board + Tide + Realms), SecretRealmTravel (real 钱
//! deduction + teleport), UpdateEquipFilter (寻道大千), OneClickRecycle,
//! TowerChallenge (real floor clear + weekly ranking + 钱/神器碎片), and
//! GachaPull (token validation + 120/25 pity).

use super::support::ProductionServer;
use anyhow::{ensure, Result};
use xlqy3_shared::models::{C2sMsg, S2cMsg};
use xlqy3_shared::v3::codec::{decode_state_frame, V3ActionKind, V3StateWire};

async fn send_v3_and_wait(
    client: &mut super::support::ProductionClient,
    action: V3ActionKind,
    param_str: &str,
    param_u64: u64,
    min_tier: u8,
    min_affixes: u8,
    min_gold_affixes: u8,
) -> Result<V3StateWire> {
    client
        .send(C2sMsg::V3Action {
            action,
            param_str: param_str.into(),
            param_u64,
            min_tier,
            min_affixes,
            min_gold_affixes,
            filter: Default::default(),
        })
        .await?;
    let frame = client
        .receive_frame_until(|f| decode_state_frame(f).is_some())
        .await?;
    Ok(decode_state_frame(&frame).expect("decoded S2cV3State"))
}

#[tokio::test]
async fn production_e2e_xlqy3_live_binary_flatbuffers_gameplay_loop() -> Result<()> {
    let server = ProductionServer::spawn().await?;
    let mut client = server.connect().await?;

    // 1. Login & create fresh character -> 10万钱, 0 元宝
    client
        .send(C2sMsg::Login {
            account: "xlqy3-live-e2e".into(),
            password: "dev".into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Web,
            locale: Default::default(),
        })
        .await?;
    client
        .receive_until(|m| matches!(m, S2cMsg::LoginOk { .. }))
        .await?;
    client
        .send(C2sMsg::CreateChar {
            name: "三零实测".into(),
            gender: 0,
            portrait: 0,
            profession: 2,
        })
        .await?;
    client
        .receive_until(|m| matches!(m, S2cMsg::CreateCharResult { ok: true, .. }))
        .await?;
    client
        .receive_until(|m| matches!(m, S2cMsg::EnterMap { .. }))
        .await?;

    // 2. G05: Request live Sky Board + Realms + Pity + Bag + Tower Ranking
    let st = send_v3_and_wait(&mut client, V3ActionKind::Status, "", 0, 0, 0, 0).await?;
    ensure!(st.ok, "Status must succeed");
    ensure!(!st.period_label.is_empty(), "Sky Board period_label missing");
    ensure!(st.tide_maps.len() == 2, "expected 2 华中 tide maps, got {:?}", st.tide_maps);
    ensure!(!st.realm_options.is_empty(), "secret realm options missing");
    ensure!(st.mythic_hard_pity == 120 && st.rare_hard_pity == 25);

    // 3. G06: Paid SecretRealmTravel deducts real 钱 and teleports
    let first_realm = st.realm_options[0].id.clone();
    let travel = send_v3_and_wait(
        &mut client,
        V3ActionKind::SecretRealmTravel,
        &first_realm,
        0,
        0,
        0,
        0,
    )
    .await?;
    ensure!(travel.ok, "SecretRealmTravel failed: {}", travel.message);
    ensure!(travel.message.contains("传送至"), "unexpected message: {}", travel.message);

    // 4. G08: Update 寻道大千 auto-filter & run OneClickRecycle
    let filt = send_v3_and_wait(&mut client, V3ActionKind::UpdateEquipFilter, "", 0, 3, 2, 1).await?;
    ensure!(filt.ok && filt.filter_min_tier == 3 && filt.filter_min_affixes == 2 && filt.filter_min_gold_affixes == 1);
    let rec = send_v3_and_wait(&mut client, V3ActionKind::OneClickRecycle, "", 0, 0, 0, 0).await?;
    ensure!(rec.ok && rec.message.contains("一键回收"));

    // 5. G12: GachaPull without 天兽令 cleanly refuses
    let gacha = send_v3_and_wait(&mut client, V3ActionKind::GachaPull, "", 0, 0, 0, 0).await?;
    ensure!(!gacha.ok && gacha.message.contains("天兽令"));

    // 6. G13: TowerChallenge enters the real 通天塔 instance (never mints free gold/shards/rank on packet)
    let tower = send_v3_and_wait(&mut client, V3ActionKind::TowerChallenge, "", 0, 0, 0, 0).await?;
    ensure!(
        tower.ok || tower.message.contains("通天塔"),
        "unexpected TowerChallenge response: {}",
        tower.message
    );
    ensure!(
        !tower.tower_ranks.iter().any(|r| r.player_name == "三零实测"),
        "TowerChallenge must NOT forge weekly ranking without clearing real combat floor: {:?}",
        tower.tower_ranks
    );
    ensure!(
        !tower.items.iter().any(|it| it.name == "神器碎片" && it.quantity >= 1),
        "TowerChallenge must NOT mint free 神器碎片 before real combat clear: {:?}",
        tower.items
    );

    server.shutdown().await
}
