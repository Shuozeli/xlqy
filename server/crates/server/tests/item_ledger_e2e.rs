#![cfg(all(unix, feature = "test-world-harness"))]

//! The item ledger of the production binary: whatever two players do, the
//! ledger knows why, and its balances are what the save has.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{ensure, Context, Result};
use support::{ProductionClient, ProductionServer, TestWorldCredentials};
use xlqy3_shared::mailbox::MailboxAction;
use xlqy3_shared::models::C2sMsg;
use xlqy3_shared::models::{
    Inventory, ItemContainer, PlayerState, S2cMsg, TradeCommand, VendingCommand,
};

const LEFT: &str = "账本甲";
const RIGHT: &str = "账本乙";
const SWORD: &str = "虎影刀";
const GEM: &str = "强化宝石";
const FOOD: &str = "馒头";
const HERB: &str = "止血散";
/// `C2sMsg::Craft`'s action for the enhancement window's OK.
const ENHANCE: u8 = 21;

fn world(places: [(&str, u16, u16); 2]) -> String {
    let character = |id: &str, name: &str, place: (&str, u16, u16), strong: bool| {
        let body = if strong { 900 } else { 10 };
        serde_json::json!({
            "id": format!("{id}-account"),
            "password": { "kind": "test-default" },
            "characters": [{
                "id": id,
                "name": name,
                "archetype": "fresh-character",
                "profession": "taoist",
                "gender": "male",
                "level": 90,
                "ascension": 3,
                "numen": 1_000_000,
                "attributes": {
                    "strength": body, "celerity": body, "body": body, "soul": body,
                    "fight_points": 0
                },
                "currencies": { "gold": 10_000_000 },
                "location": { "map": place.0, "x": place.1, "y": place.2 },
                "bag": [
                    { "slot": 0, "item": SWORD, "item_class": 4 },
                    { "slot": 1, "item": GEM, "quantity": 60 },
                    { "slot": 2, "item": FOOD, "quantity": 9 },
                    { "slot": 3, "item": HERB, "quantity": 5 }
                ]
            }]
        })
    };
    let [left, right] = places;
    serde_json::json!({
        "format": "xlqy-test-world",
        "id": "item-ledger/two",
        "random_seed": 261228,
        "clock": { "kind": "system" },
        "accounts": [
            character("ledger-left", LEFT, left, true),
            character("ledger-right", RIGHT, right, false),
        ],
        "guilds": []
    })
    .to_string()
}

/// The servers here take their admin socket from the environment, which both
/// tests set.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A private folder for the admin tool's socket.
struct Admin(PathBuf);

impl Admin {
    fn new() -> Result<Self> {
        let id = &uuid::Uuid::new_v4().simple().to_string()[..12];
        let folder = std::env::temp_dir().join(format!("xlqy-led-{id}"));
        std::fs::create_dir(&folder)?;
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700))?;
        Ok(Self(folder))
    }

    fn socket(&self) -> PathBuf {
        self.0.join("admin.sock")
    }

    async fn run(&self, words: &[&str]) -> Result<String> {
        let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_server"))
            .arg("admin")
            .args(words)
            .env("XLQY_ADMIN_SOCKET", self.socket())
            .output()
            .await?;
        let text = String::from_utf8([output.stdout, output.stderr].concat())?;
        println!("$ server admin {}\n{text}", words.join(" "));
        ensure!(output.status.success(), "{words:?}: {text}");
        Ok(text)
    }
}

impl Drop for Admin {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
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

fn move_item(from: (ItemContainer, u16), to: (ItemContainer, u16)) -> C2sMsg {
    C2sMsg::MoveItem {
        from_container: from.0,
        from_slot: from.1,
        to_container: to.0,
        to_slot: to.1,
    }
}

fn trade(command: TradeCommand, partner: &str, bag_slot: u16, gold: u64) -> C2sMsg {
    C2sMsg::TradeCommand {
        command,
        target_id: String::new(),
        partner_name: partner.into(),
        bag_slot,
        offer_slot: 0,
        gold,
    }
}

fn stall(command: VendingCommand, slot: u8, unit_price: u64) -> C2sMsg {
    C2sMsg::VendingCommand {
        command,
        target_id: String::new(),
        slot,
        unit_price,
        advertisement: "HAOHUO".into(),
    }
}

fn count(inventory: &Inventory, name: &str) -> u32 {
    let items = inventory.bag.iter().flatten();
    let items = items.filter(|item| item.name == name);
    items.map(|item| u32::from(item.quantity)).sum()
}

fn slot_of(inventory: &Inventory, name: &str) -> Result<u16> {
    let slot = inventory
        .bag
        .iter()
        .position(|item| item.as_ref().is_some_and(|item| item.name == name));
    Ok(u16::try_from(slot.with_context(|| format!("no {name}"))?)?)
}

async fn enhance(client: &mut ProductionClient, slot: u16) -> Result<Inventory> {
    let (bag, craft) = ((ItemContainer::Bag, slot), (ItemContainer::Craft, 0));
    let ready = act(client, move_item(bag, craft), |inv| inv.craft[0].is_some()).await?;
    let confirm = C2sMsg::Craft {
        discard_guard: 0,
        action: ENHANCE,
        recipe: String::new(),
        quantity: 1,
    };
    let better = |inv: &Inventory| inv.craft[0].as_ref().is_some_and(|it| it.enchant > 0);
    // Not every try brings a star, but every one takes a gem.
    let mut had = count(&ready, GEM);
    for _ in 0..10 {
        let tried = |inv: &Inventory| better(inv) || count(inv, GEM) < had;
        let now = act(client, confirm.clone(), tried).await?;
        if better(&now) {
            break;
        }
        had = count(&now, GEM);
    }
    act(client, move_item(craft, bag), |inv| inv.craft[0].is_none()).await
}

/// `left` gives what is in `slot` for 1000 gold.
async fn trade_sword(
    left: &mut ProductionClient,
    right: &mut ProductionClient,
    slot: u16,
) -> Result<()> {
    left.send(trade(TradeCommand::Request, RIGHT, 0, 0)).await?;
    right
        .receive_until(|message| matches!(message, S2cMsg::TradeInvitation { .. }))
        .await?;
    right.send(trade(TradeCommand::Accept, LEFT, 0, 0)).await?;
    for client in [&mut *left, &mut *right] {
        client
            .receive_until(|message| matches!(message, S2cMsg::TradeState { active: true, .. }))
            .await?;
    }
    left.send(trade(TradeCommand::AddItem, "", slot, 0)).await?;
    right
        .receive_until(
            |message| matches!(message, S2cMsg::TradeState { partner_items, .. } if !partner_items.is_empty()),
        )
        .await?;
    right
        .send(trade(TradeCommand::SetGold, "", 0, 1_000))
        .await?;
    left.receive_until(|message| {
        matches!(
            message,
            S2cMsg::TradeState {
                partner_gold: 1_000,
                ..
            }
        )
    })
    .await?;
    left.send(trade(TradeCommand::Lock, "", 0, 0)).await?;
    right.send(trade(TradeCommand::Lock, "", 0, 0)).await?;
    for client in [&mut *left, &mut *right] {
        client
            .receive_until(|message| {
                matches!(
                    message,
                    S2cMsg::TradeState {
                        self_locked: true,
                        partner_locked: true,
                        ..
                    }
                )
            })
            .await?;
    }
    left.send(trade(TradeCommand::Confirm, "", 0, 0)).await?;
    right.send(trade(TradeCommand::Confirm, "", 0, 0)).await?;
    for client in [left, right] {
        client
            .receive_until(|message| {
                matches!(
                    message,
                    S2cMsg::TradeState {
                        completed: true,
                        ..
                    }
                )
            })
            .await?;
    }
    Ok(())
}

/// `right` sells one 馒头 to `left` from its stall.
async fn sell_food(left: &mut ProductionClient, right: &mut ProductionClient) -> Result<()> {
    let goods = move_item((ItemContainer::Bag, 2), (ItemContainer::Sale, 0));
    act(right, goods, |inv| inv.sale[0].is_some()).await?;
    right
        .send(stall(VendingCommand::SetPrice, 0, 5_000))
        .await?;
    right
        .send(stall(VendingCommand::SetAdvertisement, 0, 0))
        .await?;
    right.send(stall(VendingCommand::Start, 0, 0)).await?;
    let done = |wanted: VendingCommand| move |message: &S2cMsg| matches!(message, S2cMsg::VendingResult { command, ok: true, .. } if *command == wanted);
    let open = right.receive_until(done(VendingCommand::Start)).await?;
    let S2cMsg::VendingResult { seller_id, .. } = open else {
        unreachable!()
    };
    left.send(C2sMsg::BuyVendingItem {
        seller_id,
        slot: 0,
        quantity: 1,
        expected_unit_price: 5_000,
    })
    .await?;
    left.receive_until(done(VendingCommand::Buy)).await?;
    right.send(stall(VendingCommand::Stop, 0, 0)).await?;
    right.receive_until(done(VendingCommand::Stop)).await?;
    Ok(())
}

/// Take up everything that lies on the ground, until some of it is there.
async fn pick_up(client: &mut ProductionClient) -> Result<()> {
    let lies = |message: &S2cMsg| matches!(message, S2cMsg::FloorItem { appeared: true, .. });
    let S2cMsg::FloorItem { item, .. } = client.receive_until(lies).await? else {
        unreachable!()
    };
    let there = |inv: &Inventory| count(inv, &item.name) > 0;
    let drop_id = item.id.clone();
    act(client, C2sMsg::Pickup { drop_id }, there).await?;
    Ok(())
}

fn file(server: &ProductionServer) -> Result<&Path> {
    let file = server.storage_url.strip_prefix("sqlite://");
    Ok(Path::new(file.context("storage url")?))
}

fn stored(server: &ProductionServer, name: &str) -> Result<PlayerState> {
    let connection = rusqlite::Connection::open(file(server)?)?;
    let sql = "SELECT json_extract(data, '$.player') FROM characters WHERE name = ?1";
    let json: String = connection.query_row(sql, [name], |row| row.get(0))?;
    Ok(serde_json::from_str(&json)?)
}

/// What the ledger says `name` has: the sum of all its entries.
fn summed(server: &ProductionServer, name: &str, item: &str) -> Result<i64> {
    let stem = file(server)?.file_stem().context("a file name")?;
    let ledger = format!("{}.item_ledger.sqlite3", stem.to_string_lossy());
    let connection = rusqlite::Connection::open(file(server)?.with_file_name(ledger))?;
    let sql = "SELECT IFNULL(SUM(entry.amount), 0) FROM entry
         JOIN who ON who.id = entry.who JOIN what ON what.id = entry.what
         WHERE who.name = ?1 AND what.name = ?2";
    Ok(connection.query_row(sql, [name, item], |row| row.get(0))?)
}

fn everything(player: &PlayerState, name: &str) -> i64 {
    let inventory = &player.inventory;
    [
        &inventory.bag,
        &inventory.equip,
        &inventory.quick,
        &inventory.craft,
        &inventory.sale,
        &inventory.store,
    ]
    .into_iter()
    .flat_map(|slots| slots.iter().flatten())
    .filter(|item| item.name == name)
    .map(|item| i64::from(item.quantity))
    .sum()
}

/// No entry without a reason, and every sum is what the save has.
fn assert_complete(server: &ProductionServer, texts: &[(&str, String)]) -> Result<()> {
    for (name, text) in texts {
        for unclear in ["来源不明", "账本缺口", "定时", "其他操作"] {
            ensure!(!text.contains(unclear), "{name}: {unclear}\n{text}");
        }
        let player = stored(server, name)?;
        let gold = i64::try_from(player.gold + player.store_gold)?;
        ensure!(summed(server, name, "gold")? == gold, "{name}: gold {gold}");
        for item in [SWORD, GEM, FOOD, HERB] {
            let (in_book, in_save) = (summed(server, name, item)?, everything(&player, item));
            ensure!(in_book == in_save, "{name}: {item} {in_book} {in_save}");
        }
    }
    Ok(())
}

/// The number after `#` in the first line that has one.
fn instance_in(text: &str) -> Result<String> {
    let (_, rest) = text.split_once('#').context("no piece")?;
    Ok(rest.chars().take_while(char::is_ascii_digit).collect())
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn everything_two_players_do_is_in_the_ledger_with_its_reason() -> Result<()> {
    // Arrange
    let _alone = ONE_AT_A_TIME.lock().await;
    let admin = Admin::new()?;
    std::env::set_var("XLQY_E2E_ADMIN_SOCKET", admin.socket());
    let world = world([("杭州城", 8142, 7777), ("杭州城", 8398, 7777)]);
    let credentials = TestWorldCredentials::new("dev");
    let mut server = ProductionServer::spawn_with_world(&world, credentials).await?;
    let mut left = server.login("ledger-left").await?;
    let mut right = server.login("ledger-right").await?;
    let bag = until_bag(&mut left, |inv| count(inv, GEM) == 60).await?;
    until_bag(&mut right, |inv| count(inv, GEM) == 60).await?;

    // Act
    left.send(C2sMsg::TransferStoreGold { amount: 500 }).await?;
    until_bag(&mut left, |_| true).await?;
    let bag = enhance(&mut left, slot_of(&bag, SWORD)?).await?;
    // How many the enhancement took is a matter of luck.
    let gems = count(&bag, GEM);
    let bag_slot = slot_of(&bag, HERB)?;
    let saved = stored(&server, LEFT)?;
    let herbs = C2sMsg::DropItem {
        discard_guard: saved.inventory.bag[usize::from(bag_slot)]
            .as_ref()
            .context("herbs")?
            .discard_guard(),
        bag_slot,
        quantity: 5,
    };
    act(&mut left, herbs, |inv| count(inv, HERB) == 0).await?;
    trade_sword(&mut left, &mut right, slot_of(&bag, SWORD)?).await?;
    until_bag(&mut right, |inv| count(inv, SWORD) == 2).await?;
    sell_food(&mut left, &mut right).await?;
    let gift = [
        "give",
        GEM,
        "--count",
        "2",
        "--character",
        LEFT,
        "--apply",
        "--reason",
        "测试",
    ];
    admin.run(&gift).await?;
    let claim = C2sMsg::MailboxRequest {
        action: MailboxAction::ClaimAll,
        mail_id: 0,
    };
    act(&mut left, claim, |inv| count(inv, GEM) == gems + 2).await?;
    drop(left);
    drop(right);
    server.restart_in_place(true).await?;
    // Offline, and online again.
    let take = [
        "remove",
        GEM,
        "--count",
        "1",
        "--character",
        RIGHT,
        "--apply",
        "--reason",
        "测试",
    ];
    admin.run(&take).await?;
    let mut left = server.login("ledger-left").await?;
    let right = server.login("ledger-right").await?;
    let bag = until_bag(&mut left, |inv| count(inv, FOOD) > 0).await?;
    let food = C2sMsg::UseItem {
        container: ItemContainer::Bag,
        slot: slot_of(&bag, FOOD)?,
    };
    let less = count(&bag, FOOD) - 1;
    act(&mut left, food, |inv| count(inv, FOOD) == less).await?;
    tokio::time::sleep(Duration::from_secs(2)).await;

    // Assert
    let of_left = admin
        .run(&["ledger", "--character", LEFT, "--limit", "500"])
        .await?;
    let of_right = admin
        .run(&["ledger", "--character", RIGHT, "--limit", "500"])
        .await?;
    let sword = admin
        .run(&["ledger", "--character", RIGHT, "--item", SWORD])
        .await?;
    let traded = sword
        .lines()
        .find(|line| line.contains("交易"))
        .context("no trade")?;
    let instance = instance_in(traded)?;
    let life = admin.run(&["ledger", "--instance", &instance]).await?;
    let top = admin.run(&["ledger", "top", "--item", "仙币"]).await?;
    let by_mail = admin
        .run(&["ledger", "--item", GEM, "--source", "邮件"])
        .await?;
    for reason in ["强化", "交易", "摆摊", "邮件", "丢弃", "仓库", "使用物品"] {
        assert!(of_left.contains(reason), "{reason} is missing");
    }
    assert!(of_right.contains("管理改动（第 2 号）"), "{of_right}");
    assert!(
        life.contains(LEFT) && life.contains(RIGHT) && life.contains("强化"),
        "{life}"
    );
    assert!(top.contains(&format!("1. {RIGHT}  得到 5000")), "{top}");
    assert!(by_mail.contains("+2"), "{by_mail}");
    drop((left, right));
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_complete(&server, &[(LEFT, of_left), (RIGHT, of_right)])?;
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn what_a_death_and_a_killed_server_cost_is_in_the_ledger() -> Result<()> {
    // Arrange
    let _alone = ONE_AT_A_TIME.lock().await;
    let admin = Admin::new()?;
    std::env::set_var("XLQY_E2E_ADMIN_SOCKET", admin.socket());
    let world = world([("仙霞岭", 22112, 4240), ("仙霞岭", 22176, 4240)]);
    let credentials = TestWorldCredentials::new("dev");
    let mut server = ProductionServer::spawn_with_world(&world, credentials).await?;
    // A character without a bad name keeps its goods.
    let bad_name =
        "UPDATE characters SET data = json_set(data, '$.player.honor_v2', 30) WHERE name = ?1";
    let connection = rusqlite::Connection::open(file(&server)?)?;
    ensure!(connection.execute(bad_name, [RIGHT])? == 1);
    drop(connection);
    let mut left = server.login("ledger-left").await?;
    let mut right = server.login("ledger-right").await?;
    until_bag(&mut right, |inv| count(inv, GEM) == 60).await?;
    left.send(C2sMsg::SetPkMode { mode: 2 }).await?;

    // Act
    left.send(C2sMsg::Attack {
        target_id: format!("entity/player/{RIGHT}"),
    })
    .await?;
    let dead = |message: &S2cMsg| matches!(message, S2cMsg::StateUpdate { life: ..=0, .. });
    right
        .receive_until_with_timeout(Duration::from_secs(60), dead)
        .await
        .context("nobody died")?;
    pick_up(&mut left).await.context("nothing was dropped")?;
    tokio::time::sleep(Duration::from_secs(3)).await;
    server.restart_in_place(false).await?;
    let mut right = server.login("ledger-right").await?;
    until_bag(&mut right, |_| true).await?;
    tokio::time::sleep(Duration::from_secs(2)).await;

    // Assert
    let text = admin
        .run(&["ledger", "--character", RIGHT, "--limit", "500"])
        .await?;
    assert!(text.contains("死亡掉落：仙霞岭"), "{text}");
    assert!(text.contains(&format!("对方：{LEFT}")), "{text}");
    let of_left = admin
        .run(&["ledger", "--character", LEFT, "--limit", "500"])
        .await?;
    assert!(of_left.contains("捡起：仙霞岭"), "{of_left}");
    assert_complete(&server, &[(RIGHT, text), (LEFT, of_left)])?;
    server.shutdown().await
}
