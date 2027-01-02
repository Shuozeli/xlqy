//! Stage 2 production E2E: legacy `rec.bag` (百宝囊) auto-migrates on login into
//! the single 1,000-slot `world.bag` (overflowing to 2,000-slot `world.store`),
//! and `Unequip` / `Equip` work on any page of the 1,000-slot bag.

use anyhow::{ensure, Context, Result};
use rusqlite::{params, Connection};
use xlqy3_server::v3_service::V3RuntimeService;
use xlqy3_shared::models::{ActionResultKind, C2sMsg, PlayerState, S2cMsg};
use xlqy3_shared::v3::codec::{decode_state_frame, V3ActionKind, V3StateWire};
use xlqy3_shared::v3::config::EquipTier;
use xlqy3_shared::v3::equipment::V3EquipmentItem;

use crate::support::{ProductionClient, ProductionServer, TestWorldCredentials};

const WORLD: &str =
    include_str!("../../../test-world/tests/fixtures/character-inventory-browser.world.json");
const PASSWORD: &str = "wear-full-bag-password";
const ACCOUNT: &str = "character-inventory-account";
const CHARACTER: &str = "人物背包甲";
/// The world's bag holds one here: a mount, which never joins another.
const FILLER: usize = 63;
const HEAD: u8 = 0;
const PET: &str = "冬之仙子";

/// A legacy 3.0 record with two swords and a pet waiting to migrate on login.
fn record() -> Result<String> {
    let mut service = V3RuntimeService::without_storage();
    let mut record = service.ensure_player_record(&PlayerState::default()).clone();
    for tier in [EquipTier::Divine, EquipTier::Mortal] {
        record.bag.add_equipment(V3EquipmentItem {
            item_uid: 0,
            name: "金鳞刀".into(),
            slot_kind: 0,
            tier,
            level: 60,
            enhance_stars: 0,
            affixes: vec![],
            temp_enchant: None,
        });
    }
    record.bag.add_item(PET, 8, 1, false, vec![]);
    Ok(serde_json::to_string(&record)?)
}

/// A server whose character has nothing free in the ordinary bag but `free`.
async fn serve(free: &[usize]) -> Result<ProductionServer> {
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let mut data = server
        .stored_player_envelope(ACCOUNT, CHARACTER)?
        .context("the character")?;
    let mut inventory: xlqy3_shared::models::Inventory =
        serde_json::from_value(data["player"]["inventory"].take())?;
    let filler = inventory.bag[FILLER].clone().context("filler")?;
    for (i, place) in inventory.bag.iter_mut().enumerate() {
        *place = (!free.contains(&i)).then(|| {
            let mut item = filler.clone();
            item.source_instance_id = (1000 + i) as u64;
            item
        });
    }
    data["player"]["inventory"] = serde_json::to_value(inventory)?;
    server.replace_stored_player_envelope(ACCOUNT, CHARACTER, &data)?;
    let file = server.storage_url.strip_prefix("sqlite://");
    Connection::open(file.context("storage url")?)?.execute(
        "UPDATE characters SET v3 = ?2 WHERE name = ?1",
        params![CHARACTER, record()?],
    )?;
    Ok(server)
}

/// The character online there.
async fn play(free: &[usize]) -> Result<(ProductionServer, ProductionClient)> {
    let server = serve(free).await?;
    let mut client = server.connect().await?;
    client
        .send(C2sMsg::Login {
            account: ACCOUNT.into(),
            password: PASSWORD.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Web,
            locale: Default::default(),
        })
        .await?;
    let reply = client.receive().await?;
    ensure!(matches!(reply, S2cMsg::LoginOk { .. }), "{reply:?}");
    let name = CHARACTER.into();
    client.send(C2sMsg::SelectChar { name }).await?;
    client
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?;
    Ok((server, client))
}

async fn act(
    client: &mut ProductionClient,
    action: V3ActionKind,
    word: &str,
    uid: u64,
) -> Result<V3StateWire> {
    client
        .send(C2sMsg::V3Action {
            action,
            param_str: word.into(),
            param_u64: uid,
            min_tier: 0,
            min_affixes: 0,
            min_gold_affixes: 0,
            filter: Default::default(),
        })
        .await?;
    let answers = |frame: &[u8]| {
        decode_state_frame(frame).filter(|state| !state.message.is_empty())
    };
    let frame = client.receive_frame_until(|frame| answers(frame).is_some()).await?;
    answers(&frame).context("a 3.0 state")
}

async fn take_off_the_helmet(client: &mut ProductionClient) -> Result<(ActionResultKind, String)> {
    client.send(C2sMsg::Unequip { equip_slot: HEAD }).await?;
    let is_answer = |message: &S2cMsg| matches!(message, S2cMsg::ActionResult { .. });
    let S2cMsg::ActionResult { result, reason, .. } = client.receive_until(is_answer).await?
    else {
        unreachable!()
    };
    Ok((result, reason))
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_legacy_vault_migrates_on_login_and_deprecated_wear_refuses() -> Result<()> {
    let (server, mut client) = play(&[7, 95, 999]).await?;
    let deprecated = act(&mut client, V3ActionKind::WearEquipment, "", 1).await?;
    ensure!(!deprecated.ok, "WearEquipment is deprecated: {}", deprecated.message);
    let rec = act(&mut client, V3ActionKind::OneClickRecycle, "", 0).await?;
    ensure!(rec.ok, "OneClickRecycle on world.bag: {}", rec.message);
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_a_free_place_on_a_later_page_takes_what_is_taken_off() -> Result<()> {
    // 4 free slots so the 3 migrated items land first and 1 slot remains for the helmet.
    let (server, mut client) = play(&[996, 997, 998, 999]).await?;
    let (result, reason) = take_off_the_helmet(&mut client).await?;
    ensure!(result == ActionResultKind::Accepted, "{reason}");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_a_full_ordinary_bag_overflows_migration_to_store_and_rejects_unequip() -> Result<()> {
    let (server, mut client) = play(&[]).await?;
    let helmet = take_off_the_helmet(&mut client).await?;
    ensure!(helmet == (ActionResultKind::Rejected, "inventory-full".into()), "{helmet:?}");
    server.shutdown().await
}
