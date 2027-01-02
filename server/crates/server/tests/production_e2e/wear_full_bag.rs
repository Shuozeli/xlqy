//! 穿戴 and 出战 out of 3.0's own bag (百宝囊), against the production server:
//! any free place of the 1000 in the ordinary bag will do, on whichever page,
//! and with none left the refusal names the bag that is full. The player's
//! 百宝囊 is empty but for the piece itself, as after 一键回收.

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
const FULL: &str = "普通背包已满（1000/1000），请先腾出一格";

/// A 3.0 record with a sword worth keeping, one that 一键回收 takes, and a pet.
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

/// The answer to a 3.0 action. States without a word come by themselves.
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

/// After 一键回收 only the good sword is left; the player puts it on.
async fn recycle_and_wear(client: &mut ProductionClient) -> Result<V3StateWire> {
    let left = act(client, V3ActionKind::OneClickRecycle, "", 0).await?.equips;
    ensure!(left.len() == 1, "{left:?}");
    act(client, V3ActionKind::WearEquipment, "", left[0].item_uid).await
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
async fn production_a_free_place_on_any_page_is_enough_to_change_equipment() -> Result<()> {
    // The first, a middle and the last page; and the first page alone full.
    let later_pages: Vec<usize> = (40..1000).collect();
    for free in [
        &[7][..],
        &[95],
        &[199],
        &[255],
        &[256],
        &[999],
        &later_pages,
    ] {
        // Arrange
        let (server, mut client) = play(free).await?;

        // Act
        let worn = recycle_and_wear(&mut client).await?;

        // Assert
        ensure!(worn.ok && worn.equips.is_empty(), "{free:?}: {}", worn.message);
        server.shutdown().await?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_a_free_place_on_a_later_page_takes_what_is_taken_off() -> Result<()> {
    // Arrange
    let (server, mut client) = play(&[999]).await?;

    // Act
    let (result, reason) = take_off_the_helmet(&mut client).await?;

    // Assert
    ensure!(result == ActionResultKind::Accepted, "{reason}");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_a_full_ordinary_bag_is_named_when_equipment_cannot_change() -> Result<()> {
    // Arrange
    let (server, mut client) = play(&[]).await?;

    // Act
    let refused = recycle_and_wear(&mut client).await?;
    let pet = act(
        &mut client,
        V3ActionKind::Status,
        &format!("summon_pet:{PET}"),
        0,
    )
    .await?;
    let helmet = take_off_the_helmet(&mut client).await?;
    let (bag_slot, quantity) = (95, 1);
    let mut data = server
        .stored_player_envelope(ACCOUNT, CHARACTER)?
        .context("save")?;
    let inv: xlqy3_shared::models::Inventory =
        serde_json::from_value(data["player"]["inventory"].take())?;
    let discard_guard = inv.bag[usize::from(bag_slot)]
        .as_ref()
        .context("filler")?
        .discard_guard();
    client
        .send(C2sMsg::DropItem {
            discard_guard,
            bag_slot,
            quantity,
        })
        .await?;
    let gone = |message: &S2cMsg| matches!(message, S2cMsg::Inventory { inv, .. } if inv.bag[95].is_none());
    client.receive_until(gone).await?;
    let uid = refused.equips[0].item_uid;
    let worn = act(&mut client, V3ActionKind::WearEquipment, "", uid).await?;

    // Assert
    ensure!(!refused.ok && refused.message == FULL, "{}", refused.message);
    ensure!(refused.equips.len() == 1, "the piece stays");
    ensure!(!pet.ok && pet.message == FULL, "{}", pet.message);
    ensure!(helmet == (ActionResultKind::Rejected, "inventory-full".into()), "{helmet:?}");
    ensure!(worn.ok && worn.equips.is_empty(), "{}", worn.message);
    server.shutdown().await
}
