#![cfg(all(unix, feature = "test-world-harness"))]

//! 回城卷轴 and 随机传送卷轴 from the production binary: an older character
//! gets one mail, whatever the server goes through afterwards, and what it
//! takes from it carries it home.

mod support;

use std::time::Duration;

use anyhow::{Context, Result};
use support::{ProductionClient, ProductionServer, TestWorldCredentials};
use xlqy3_shared::mailbox::{codec, MailboxAction};
use xlqy3_shared::models::{ActionResultKind, C2sMsg, Inventory, ItemContainer, S2cMsg};

const ACCOUNT: &str = "scroll-account";
const HANDLE: &str = "scroll-owner";
const NAME: &str = "卷轴旅人";
const SCROLLS: [&str; 2] = ["回城卷轴", "随机传送卷轴"];
const NOTE: &str = "/player/task_state/source_values/TravelScrolls/Given";

fn world() -> String {
    serde_json::json!({
        "format": "xlqy-test-world",
        "id": "travel/scrolls",
        "random_seed": 261229,
        "clock": { "kind": "system" },
        "accounts": [{
            "id": ACCOUNT,
            "password": { "kind": "test-default" },
            "characters": [{
                "id": HANDLE,
                "name": NAME,
                "archetype": "fresh-character",
                "profession": "taoist",
                "gender": "male",
                "level": 60,
                "currencies": { "gold": 100_000 },
                "location": { "map": "仙霞岭", "x": 8142, "y": 7777 }
            }]
        }],
        "guilds": []
    })
    .to_string()
}

/// A server whose character was saved before anybody gave out these scrolls.
async fn from_before() -> Result<ProductionServer> {
    let server =
        ProductionServer::spawn_with_world(&world(), TestWorldCredentials::new("scrolls")).await?;
    let mut save = server
        .stored_player_envelope(ACCOUNT, NAME)?
        .context("no save")?;
    let values = save
        .pointer_mut("/player/task_state/source_values")
        .context("no values")?;
    let values = values.as_object_mut().context("no object")?;
    values.remove("TravelScrolls").context("no note")?;
    save["player"]["return_map"] = "杭州城".into();
    server.replace_stored_player_envelope(ACCOUNT, NAME, &save)?;
    Ok(server)
}

/// How many such mails the character has, and how many are not claimed.
async fn mails(client: &mut ProductionClient) -> Result<(usize, usize)> {
    let action = MailboxAction::Status;
    client
        .send(C2sMsg::MailboxRequest { action, mail_id: 0 })
        .await?;
    let status = client.receive_frame(codec::decode_status_frame).await?;
    let ours = || {
        status
            .mails
            .iter()
            .filter(|mail| mail.title == "送你两张传送卷轴")
    };
    Ok((ours().count(), ours().filter(|mail| !mail.claimed).count()))
}

fn scrolls(inventory: &Inventory) -> Vec<(String, u16, bool)> {
    let bag = inventory.bag.iter().flatten();
    bag.filter(|item| SCROLLS.contains(&item.name.as_str()))
        .map(|item| (item.name.clone(), item.quantity, item.bound))
        .collect()
}

async fn bag(client: &mut ProductionClient, enough: usize) -> Result<Inventory> {
    let there = |message: &S2cMsg| matches!(message, S2cMsg::Inventory { inv, .. } if scrolls(inv).len() >= enough);
    match client.receive_until(there).await? {
        S2cMsg::Inventory { inv, .. } => Ok(inv),
        _ => unreachable!(),
    }
}

fn use_item(inventory: &Inventory, name: &str) -> Result<C2sMsg> {
    let mut slots = inventory.bag.iter();
    let slot = slots.position(|item| item.as_ref().is_some_and(|item| item.name == name));
    Ok(C2sMsg::UseItem {
        container: ItemContainer::Bag,
        slot: u16::try_from(slot.context("no such scroll")?)?,
    })
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn one_mail_comes_and_its_scrolls_carry_home() -> Result<()> {
    // Arrange
    let server = from_before().await?;
    let mut client = server.login(HANDLE).await?;

    // Act: it is there at once, and only once whatever happens.
    let first = mails(&mut client).await?;
    drop(client);
    let server = server.restart().await?;
    let mut client = server.login(HANDLE).await?;
    let after_a_crash = mails(&mut client).await?;
    drop(client);
    tokio::time::sleep(Duration::from_secs(1)).await;
    let mut client = server.login(HANDLE).await?;
    let after_a_login = mails(&mut client).await?;
    let action = MailboxAction::ClaimAll;
    client
        .send(C2sMsg::MailboxRequest { action, mail_id: 0 })
        .await?;
    let inventory = bag(&mut client, 2).await?;

    // Assert
    assert_eq!([first, after_a_crash, after_a_login], [(1, 1); 3]);
    let wanted = SCROLLS.map(|name| (name.to_owned(), 1, true));
    assert_eq!(scrolls(&inventory), wanted);

    // Act: home at once, and not again before ten seconds are over.
    client.send(use_item(&inventory, SCROLLS[0])?).await?;
    let entered = client
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?;
    tokio::time::sleep(Duration::from_millis(2_100)).await;
    client.send(use_item(&inventory, SCROLLS[0])?).await?;
    let refused = client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::ActionResult {
                    result: ActionResultKind::Rejected,
                    ..
                }
            )
        })
        .await?;
    let line = client
        .receive_until(|message| {
            matches!(message, S2cMsg::Chat { text, .. } if text.ends_with("秒后才能再次使用回城卷轴"))
        })
        .await;
    drop(client);
    let (server, _) = server.graceful_restart().await?;
    let mut client = server.login(HANDLE).await?;
    let inventory = bag(&mut client, 2).await?;
    let last = mails(&mut client).await?;

    // Assert
    assert!(format!("{entered:?}").contains("杭州城"), "{entered:?}");
    assert!(
        format!("{refused:?}").contains("item-cooldown"),
        "{refused:?}"
    );
    line.context("no line in the chat")?;
    assert_eq!(scrolls(&inventory), wanted);
    assert_eq!(last, (1, 0));
    let save = server
        .stored_player_envelope(ACCOUNT, NAME)?
        .context("no save")?;
    assert_eq!(save.pointer(NOTE), Some(&1.into()));
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_crash_at_the_first_login_neither_loses_nor_doubles_the_mail() -> Result<()> {
    for wait in [0, 5, 20, 80] {
        // Arrange
        let server = from_before().await?;
        let client = server.login(HANDLE).await?;

        // Act
        tokio::time::sleep(Duration::from_millis(wait)).await;
        drop(client);
        let server = server.restart().await?;
        let mut client = server.login(HANDLE).await?;

        // Assert
        assert_eq!(mails(&mut client).await?, (1, 1), "after {wait} ms");
        server.shutdown().await?;
    }
    Ok(())
}
