#![cfg(all(unix, feature = "test-world-harness"))]

//! The gift of a holiday from the production binary: it comes by mail, once
//! per account, and its bound pills keep their last day whatever is done with
//! them.

mod support;

use std::time::Duration;

use anyhow::{ensure, Context, Result};
use support::{ProductionClient, ProductionServer, TestWorldCredentials};
use xlqy3_shared::mailbox::{codec, MailboxAction, MailboxStatus};
use xlqy3_shared::models::{
    C2sMsg, Inventory, ItemContainer, ItemSlot, S2cMsg, TradeCommand, VendingCommand,
};

const FIRST: &str = "礼物甲";
const OTHER: &str = "礼物丙";
const TITLE: &str = "元旦礼物";
const PILL: &str = "嗜血丹";
const OWN: u16 = 4;

fn local(date: &str, time: &str) -> chrono::DateTime<chrono::Local> {
    let at = format!("{date}T{time}").parse::<chrono::NaiveDateTime>();
    at.unwrap().and_local_timezone(chrono::Local).unwrap()
}

fn day(date: &str) -> i32 {
    let date: chrono::NaiveDate = date.parse().unwrap();
    (date - chrono::NaiveDate::default()).num_days() as i32
}

/// One account with two characters, and another with one; everybody has some
/// pills of his own.
fn world(date: &str, time: &str) -> String {
    let character = |id: &str, name: &str, x: u16| {
        serde_json::json!({
            "id": id,
            "name": name,
            "archetype": "fresh-character",
            "profession": "taoist",
            "gender": "male",
            "level": 60,
            "location": { "map": "杭州城", "x": x, "y": 7777 },
            "currencies": { "gold": 100_000 },
            "bag": [{ "slot": 0, "item": PILL, "quantity": OWN }]
        })
    };
    let account = |id: &str, characters: Vec<serde_json::Value>| {
        serde_json::json!({
            "id": id,
            "password": { "kind": "test-default" },
            "characters": characters
        })
    };
    serde_json::json!({
        "format": "xlqy-test-world",
        "id": "holiday/gift",
        "random_seed": 270101,
        "clock": { "kind": "controlled", "unix_ms": local(date, time).timestamp_millis() },
        "accounts": [
            account("gift-one", vec![
                character("gift-first", FIRST, 8142),
                character("gift-second", "礼物乙", 8142),
            ]),
            account("gift-two", vec![character("gift-other", OTHER, 8398)]),
        ],
        "guilds": []
    })
    .to_string()
}

async fn start(date: &str, time: &str) -> Result<ProductionServer> {
    let credentials = TestWorldCredentials::new("holiday");
    ProductionServer::spawn_with_world(&world(date, time), credentials).await
}

fn gifts(status: &MailboxStatus) -> usize {
    status
        .mails
        .iter()
        .filter(|mail| mail.title == TITLE)
        .count()
}

/// The mails once the gift is among them.
async fn until_gift(client: &mut ProductionClient) -> Result<MailboxStatus> {
    let there = |frame: &[u8]| codec::decode_status_frame(frame).is_some_and(|it| gifts(&it) > 0);
    let frame = client.receive_frame_until(there).await.context("no gift")?;
    codec::decode_status_frame(&frame).context("mails")
}

/// How many gifts the mailbox has after some seconds of play.
async fn gifts_later(client: &mut ProductionClient) -> Result<usize> {
    client
        .receive_raw_frames_for(Duration::from_secs(4))
        .await?;
    let action = MailboxAction::Status;
    client
        .send(C2sMsg::MailboxRequest { action, mail_id: 0 })
        .await?;
    client
        .receive_frame(codec::decode_status_frame)
        .await
        .map(|status| gifts(&status))
}

async fn until_bag(
    client: &mut ProductionClient,
    there: impl Fn(&Inventory) -> bool,
) -> Result<Inventory> {
    let bag = |message: &S2cMsg| matches!(message, S2cMsg::Inventory { inv, .. } if there(inv));
    match client.receive_until(bag).await? {
        S2cMsg::Inventory { inv, .. } => Ok(inv),
        _ => unreachable!(),
    }
}

/// Send `message` and wait for a bag in which `there` holds.
async fn act(
    client: &mut ProductionClient,
    message: C2sMsg,
    there: impl Fn(&Inventory) -> bool,
) -> Result<Inventory> {
    let what = format!("{message:?}");
    client.send(message).await?;
    until_bag(client, there).await.context(what)
}

async fn claim(client: &mut ProductionClient) -> Result<Inventory> {
    let action = MailboxAction::ClaimAll;
    let claim = C2sMsg::MailboxRequest { action, mail_id: 0 };
    act(client, claim, |inv| pills(inv, |item| item.bound) == 43).await
}

fn everything(inventory: &Inventory) -> impl Iterator<Item = &ItemSlot> {
    let places = [
        &inventory.bag,
        &inventory.store,
        &inventory.sale,
        &inventory.trade,
    ];
    places.into_iter().flat_map(|slots| slots.iter().flatten())
}

fn pills(inventory: &Inventory, which: impl Fn(&ItemSlot) -> bool) -> u16 {
    everything(inventory)
        .filter(|item| which(item))
        .map(|item| item.quantity)
        .sum()
}

/// Every pill of the gift has its last day, and the own ones have none.
fn check_terms(inventory: &Inventory, last_day: i32, given: u16) -> Result<()> {
    let of_gift = pills(inventory, |item| {
        item.bound && item.expires_at_day == last_day
    });
    let own = pills(inventory, |item| !item.bound && item.expires_at_day == 0);
    ensure!(
        (of_gift, own) == (given, OWN),
        "{of_gift} and {own} in {inventory:?}"
    );
    Ok(())
}

fn slot_of(inventory: &Inventory, bound: bool) -> Result<u16> {
    let mut slots = inventory.bag.iter();
    let slot = slots.position(|item| {
        item.as_ref()
            .is_some_and(|item| item.name == PILL && item.bound == bound)
    });
    Ok(u16::try_from(slot.context("no such pill")?)?)
}

fn move_item(from: (ItemContainer, u16), to: (ItemContainer, u16)) -> C2sMsg {
    C2sMsg::MoveItem {
        from_container: from.0,
        from_slot: from.1,
        to_container: to.0,
        to_slot: to.1,
    }
}

fn stall(command: VendingCommand, unit_price: u64) -> C2sMsg {
    C2sMsg::VendingCommand {
        command,
        target_id: String::new(),
        slot: 0,
        unit_price,
        advertisement: "HAOHUO".into(),
    }
}

fn trade(command: TradeCommand, partner: &str, bag_slot: u16) -> C2sMsg {
    C2sMsg::TradeCommand {
        command,
        target_id: String::new(),
        partner_name: partner.into(),
        bag_slot,
        offer_slot: 0,
        gold: 0,
    }
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn the_gift_comes_once_per_account_and_its_pills_keep_their_terms() -> Result<()> {
    use ItemContainer::{Bag, Sale, Store};

    // Arrange
    let last_day = day("2027-01-08");
    let server = start("2027-01-01", "12:00:00").await?;
    let mut first = server.login("gift-first").await?;
    let mut other = server.login("gift-other").await?;

    // Act: it comes, and is taken.
    let mails = until_gift(&mut first).await?;
    let bag = claim(&mut first).await?;

    // Assert
    assert_eq!(gifts(&mails), 1);
    check_terms(&bag, last_day, 43)?;

    // Act: split, put away, bring back, merge with one's own, sort.
    let slot = slot_of(&bag, true)?;
    let split = C2sMsg::SplitItem {
        from_slot: slot,
        quantity: 3,
        to_slot: 60,
    };
    let bag = act(&mut first, split, |inv| inv.bag[60].is_some()).await?;
    check_terms(&bag, last_day, 43)?;
    let away = move_item((Bag, 60), (Store, 5));
    let bag = act(&mut first, away, |inv| inv.store[5].is_some()).await?;
    check_terms(&bag, last_day, 43)?;
    let own = slot_of(&bag, false)?;
    let back = move_item((Store, 5), (Bag, own));
    let bag = act(&mut first, back, |inv| {
        inv.bag[usize::from(own)]
            .as_ref()
            .is_some_and(|it| it.bound)
    })
    .await?;
    check_terms(&bag, last_day, 43)?;
    let bag = act(&mut first, C2sMsg::SortBag, |_| true).await?;
    check_terms(&bag, last_day, 43)?;

    // Act: into the stall, and into a trade.
    let slot = slot_of(&bag, true)?;
    first.send(move_item((Bag, slot), (Sale, 0))).await?;
    first.send(stall(VendingCommand::SetPrice, 5_000)).await?;
    let refused = |message: &S2cMsg| {
        matches!(
            message,
            S2cMsg::VendingResult {
                command: VendingCommand::SetPrice,
                ok: false,
                ..
            }
        )
    };
    let refused = first.receive_until(refused).await;
    refused.context("it got a price")?;
    first.send(trade(TradeCommand::Request, OTHER, 0)).await?;
    other
        .receive_until(|message| matches!(message, S2cMsg::TradeInvitation { .. }))
        .await?;
    other.send(trade(TradeCommand::Accept, FIRST, 0)).await?;
    first
        .receive_until(|message| matches!(message, S2cMsg::TradeState { active: true, .. }))
        .await?;
    for slot in 0..6 {
        first.send(trade(TradeCommand::AddItem, "", slot)).await?;
    }
    let offered = |message: &S2cMsg| matches!(message, S2cMsg::TradeState { partner_items, .. } if partner_items.iter().any(|offer| offer.item.bound));
    let seen = other
        .receive_until_with_timeout(Duration::from_secs(3), offered)
        .await;
    ensure!(seen.is_err(), "a bound pill went into the trade: {seen:?}");

    // Act: the server dies the moment the other account hears of its gift.
    drop((first, other));
    let server = server.restart().await?;
    let mut second = server.login("gift-second").await?;
    let mut other = server.login("gift-other").await?;
    let of_second = gifts_later(&mut second).await?;
    let of_other = gifts_later(&mut other).await?;
    drop((second, other));
    let server = server.restart().await?;
    let mut first = server.login("gift-first").await?;
    let bag = until_bag(&mut first, |_| true).await?;
    let of_first = gifts_later(&mut first).await?;

    // Assert
    assert_eq!((of_first, of_second, of_other), (1, 0, 1));
    check_terms(&bag, last_day, 43)?;
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_crash_right_after_the_gift_neither_loses_nor_doubles_it() -> Result<()> {
    for wait in [0, 5, 20, 80] {
        // Arrange
        let server = start("2027-01-02", "12:00:00").await?;
        let mut client = server.login("gift-first").await?;

        // Act: killed as soon as the player hears of it.
        until_gift(&mut client).await?;
        tokio::time::sleep(Duration::from_millis(wait)).await;
        let server = server.restart().await?;
        let mut client = server.login("gift-first").await?;

        // Assert
        assert_eq!(gifts_later(&mut client).await?, 1, "after {wait} ms");
        server.shutdown().await?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn somebody_who_plays_at_midnight_gets_it_then() -> Result<()> {
    // Arrange
    let server = start("2026-12-31", "23:59:50").await?;
    let mut client = server.login("gift-first").await?;
    let before = gifts_later(&mut client).await?;

    // Act
    server.pause_clock().await?;
    server.advance_clock(8_000).await?;
    server.resume_clock().await?;
    until_gift(&mut client).await?;
    let bag = claim(&mut client).await?;

    // Assert
    assert_eq!(before, 0);
    check_terms(&bag, day("2027-01-08"), 43)?;
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_pill_works_until_its_last_day_is_over() -> Result<()> {
    // Arrange
    let server = start("2027-01-01", "12:00:00").await?;
    let mut client = server.login("gift-first").await?;
    until_gift(&mut client).await?;
    let bag = claim(&mut client).await?;
    let eat = |bag: &Inventory| -> Result<C2sMsg> {
        Ok(C2sMsg::UseItem {
            container: ItemContainer::Bag,
            slot: slot_of(bag, true)?,
        })
    };

    // Act
    let bag = act(&mut client, eat(&bag)?, |inv| {
        pills(inv, |it| it.bound) == 42
    })
    .await?;
    // The rest had its last day long ago.
    drop(client);
    let (server, _) = server.graceful_restart().await?;
    let mut save = server
        .stored_player_envelope("gift-one", FIRST)?
        .context("no save")?;
    let slots = save
        .pointer_mut("/player/inventory/bag")
        .context("no bag")?;
    for slot in slots.as_array_mut().context("no slots")? {
        if slot["bound"] == true {
            slot["expires_at_day"] = day("2026-01-01").into();
        }
    }
    server.replace_stored_player_envelope("gift-one", FIRST, &save)?;
    let mut client = server.login("gift-first").await?;
    let slot = slot_of(&bag, true)?;
    client.send(eat(&bag)?).await?;
    client
        .receive_until(|message| format!("{message:?}").contains("expired"))
        .await?;
    let command = xlqy3_shared::models::ItemCommand::Destroy;
    let bag = act(
        &mut client,
        C2sMsg::ItemCommand {
            discard_guard: 0,
            command,
            container: ItemContainer::Bag,
            slot,
            value: String::new(),
        },
        |inv| inv.bag[usize::from(slot)].is_none(),
    )
    .await?;

    // Assert
    assert_eq!(pills(&bag, |item| item.bound), 42 - 9);
    server.shutdown().await
}
