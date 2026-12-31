//! What players keep when the server is restarted under them: their team, and
//! nothing twice.

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use super::team_grace::{next_roster, offline, online, team, time_passes, LEADER, MEMBER, WORLD};
use super::{establish_named_trade, expect_inventory, trade_command};
use anyhow::{ensure, Context, Result};
use std::time::Duration;
use xlqy3_shared::models::{
    C2sMsg, ItemContainer, S2cMsg, TeamControlKind, TradeCommand, VendingCommand,
};
use xlqy3_shared::v3::codec::V3ActionKind;

const THIRD: &str = "世聊丙";
const TRADE_WORLD: &str =
    include_str!("../../../test-world/tests/fixtures/trade-two-party.world.json");
const STALL_WORLD: &str =
    include_str!("../../../test-world/tests/fixtures/vending-two-party.world.json");

struct Three {
    server: ProductionServer,
    clients: [ProductionClient; 3],
}

/// 甲 leads 乙 and 丙 and shares the experience.
async fn three(world: &str) -> Result<Three> {
    let credentials = TestWorldCredentials::new("chat-team-password");
    let server = ProductionServer::spawn_with_world(world, credentials).await?;
    let (mut leader, mut member) = team(&server).await?;
    let mut third = server.login("chat-team-c").await?;
    let invite = C2sMsg::TeamInvite {
        target: THIRD.into(),
    };
    leader.send(invite).await?;
    third
        .receive_until(|m| matches!(m, S2cMsg::TeamInvitation { active: true, .. }))
        .await?;
    let accept = C2sMsg::TeamAccept {
        leader: LEADER.into(),
    };
    third.send(accept).await?;
    for client in [&mut leader, &mut member, &mut third] {
        next_roster(client, |_, roster| roster.len() == 3).await?;
    }
    let share = C2sMsg::TeamControl {
        kind: TeamControlKind::SetExpMode,
        target: String::new(),
        mode: 1,
    };
    leader.send(share).await?;
    third.receive_until(is_shared_team).await?;
    Ok(Three {
        server,
        clients: [leader, member, third],
    })
}

fn is_shared_team(message: &S2cMsg) -> bool {
    matches!(message, S2cMsg::TeamUpdate { exp_mode: 1, .. })
}

/// Everything the chat said until the server closed the connection.
async fn last_words(client: &mut ProductionClient) -> Vec<String> {
    let mut lines = Vec::new();
    let _ = client
        .receive_until_with_timeout(Duration::from_secs(5), |message| {
            if let S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } = message {
                lines.push(text.clone());
            }
            false
        })
        .await;
    lines
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_team_outlives_a_restart_and_whoever_stays_away_is_offline_in_it() -> Result<()> {
    // Arrange
    let Three {
        mut server,
        mut clients,
    } = three(WORLD).await?;

    // Act
    server.restart_in_place(true).await?;
    let said = last_words(&mut clients[1]).await;
    let mut member = server.login("chat-team-b").await?;
    let (while_away, first, _) = next_roster(&mut member, |_, roster| roster.len() == 3).await?;
    let mut leader = server.login("chat-team-a").await?;
    leader.receive_until(is_shared_team).await?;
    let (lead, _, notice) = next_roster(&mut member, |_, roster| online(roster, LEADER)).await?;
    time_passes(&server, 181_000).await?;
    let personal = C2sMsg::TeamControl {
        kind: TeamControlKind::SetExpMode,
        target: String::new(),
        mode: 0,
    };
    leader.send(personal).await?;
    let (last_lead, last, left) = next_roster(&mut member, |_, _| true).await?;

    // Assert
    ensure!(
        !said
            .iter()
            .any(|line| line.contains("队长") || line.contains("离开")),
        "the stop says nothing about the team: {said:?}"
    );
    ensure!(while_away == LEADER, "{while_away}");
    ensure!(
        offline(&first, LEADER) && offline(&first, THIRD),
        "{first:?}"
    );
    ensure!(lead == LEADER && !notice, "{lead}");
    ensure!(
        last_lead == LEADER && offline(&last, THIRD) && !left,
        "{last_lead} {last:?}"
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_leader_who_does_not_come_back_leaves_the_lead_to_the_team() -> Result<()> {
    // Arrange
    let Three {
        mut server,
        clients,
    } = three(WORLD).await?;
    server.restart_in_place(true).await?;
    drop(clients);
    let mut member = server.login("chat-team-b").await?;
    let _third = server.login("chat-team-c").await?;
    let (before, _, _) = next_roster(&mut member, |_, roster| online(roster, THIRD)).await?;

    // Act
    time_passes(&server, 181_000).await?;
    let (lead, roster, _) = next_roster(&mut member, |lead, _| lead == MEMBER).await?;

    // Assert
    ensure!(before == LEADER, "{before}");
    ensure!(
        lead == MEMBER && online(&roster, THIRD) && offline(&roster, LEADER),
        "{lead} {roster:?}"
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_team_outlives_two_restarts_in_a_row_and_a_crash() -> Result<()> {
    // Arrange
    let Three {
        mut server,
        clients,
    } = three(WORLD).await?;

    // Act: nobody is back before the second one; the third one saves nothing.
    server.restart_in_place(true).await?;
    server.restart_in_place(true).await?;
    server.restart_in_place(false).await?;
    drop(clients);
    let _third = server.login("chat-team-c").await?;
    let _member = server.login("chat-team-b").await?;
    let mut leader = server.login("chat-team-a").await?;
    let (lead, roster, _) = next_roster(&mut leader, |_, roster| roster.len() == 3).await?;

    // Assert
    ensure!(lead == LEADER, "{lead}");
    ensure!(
        online(&roster, MEMBER) && online(&roster, THIRD),
        "{roster:?}"
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_restart_during_a_trade_gives_both_their_own_things_back() -> Result<()> {
    // Arrange
    let credentials = TestWorldCredentials::new("trade-password");
    let mut server = ProductionServer::spawn_with_world(TRADE_WORLD, credentials).await?;
    let mut left = server.login("trade-a").await?;
    let mut right = server.login("trade-b").await?;
    let before = [belongings(&mut left).await?, belongings(&mut right).await?];
    establish_named_trade(&mut left, &mut right, "交易甲", "交易乙").await?;
    let offers = [
        trade_command(TradeCommand::AddItem, "", 0, 0, 0),
        trade_command(TradeCommand::SetGold, "", 0, 0, 500),
        trade_command(TradeCommand::Lock, "", 0, 0, 0),
    ];
    for offer in offers {
        left.send(offer).await?;
    }
    right
        .receive_until(|m| {
            matches!(
                m,
                S2cMsg::TradeState {
                    partner_locked: true,
                    partner_gold: 500,
                    ..
                }
            )
        })
        .await?;

    // Act
    server.restart_in_place(true).await?;
    let mut left = server.login("trade-a").await?;
    let mut right = server.login("trade-b").await?;

    // Assert
    let after = [belongings(&mut left).await?, belongings(&mut right).await?];
    ensure!(before == after, "{before:?} became {after:?}");
    server.shutdown().await
}

/// How many of each thing somebody has, and the gold.
async fn belongings(client: &mut ProductionClient) -> Result<(Vec<(String, u16)>, u64)> {
    let (inventory, gold) = expect_inventory(client).await?;
    let everything = inventory.bag.iter().chain(&inventory.trade).flatten();
    let mut things: Vec<_> = everything
        .map(|item| (item.name.clone(), item.quantity))
        .collect();
    things.sort();
    Ok((things, gold))
}

/// The three with money, inside a tower run that 甲 paid 50000 for.
async fn three_in_the_tower() -> Result<Three> {
    let rich = WORLD.replace("\"gold\": 10000", "\"gold\": 200000");
    ensure!(rich != WORLD, "the fixture says it another way");
    let mut three = three(&rich).await?;
    enter_the_tower(&mut three.clients[0]).await?;
    for client in &mut three.clients[1..] {
        inside(client).await?;
    }
    Ok(three)
}

async fn enter_the_tower(leader: &mut ProductionClient) -> Result<()> {
    let enter = C2sMsg::V3Action {
        action: V3ActionKind::TowerChallenge,
        param_str: String::new(),
        param_u64: 0,
        min_tier: 0,
        min_affixes: 0,
        min_gold_affixes: 0,
        filter: Default::default(),
    };
    leader.send(enter).await?;
    inside(leader).await
}

async fn inside(client: &mut ProductionClient) -> Result<()> {
    let entered = client.receive_until(|m| matches!(m, S2cMsg::EnterMap { .. }));
    ensure!(map(&entered.await?) != "杭州城", "everybody goes in");
    Ok(())
}

/// The money 甲 has in the save once `done` with it.
async fn saved_gold(server: &ProductionServer, done: fn(u64) -> bool) -> Result<u64> {
    let (account, _, name) = server.login_identity("chat-team-a")?;
    for _ in 0..100 {
        let save = server
            .stored_player_envelope(&account, &name)?
            .unwrap_or_default();
        let gold = save["player"]["gold"].as_u64().unwrap_or(0);
        if done(gold) {
            return Ok(gold);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    anyhow::bail!("the save of 甲 does not change")
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_restart_in_the_tower_brings_everybody_to_town_and_pays_the_fee_back_once() -> Result<()>
{
    // Arrange
    let Three {
        mut server,
        clients,
    } = three_in_the_tower().await?;

    // Act: they are in the tower when the server stops.
    server.restart_in_place(true).await?;
    drop(clients);
    let mut back = Vec::new();
    for handle in ["chat-team-a", "chat-team-b", "chat-team-c"] {
        back.push(server.login(handle).await?);
    }
    let told = back[0]
        .receive_until(|m| says(m, "门票5万钱已经退回"))
        .await;
    let (lead, roster, _) = next_roster(&mut back[2], |_, roster| roster.len() == 3).await?;
    let first = saved_gold(&server, |gold| gold == 200_000).await?;
    drop(back);
    server.restart_in_place(true).await?;
    let mut gold = Vec::new();
    for handle in ["chat-team-a", "chat-team-b", "chat-team-c"] {
        gold.push(belongings(&mut server.login(handle).await?).await?.1);
    }

    // Assert
    told?;
    ensure!(first == 200_000 && gold == [200_000; 3], "{first} {gold:?}");
    ensure!(lead == LEADER, "{lead}");
    ensure!(
        online(&roster, LEADER) && online(&roster, MEMBER),
        "{roster:?}"
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_crash_pays_the_fee_back_and_leaving_the_game_does_not() -> Result<()> {
    // Arrange: the fee is in the save.
    let Three {
        mut server,
        clients,
    } = three_in_the_tower().await?;
    saved_gold(&server, |gold| gold == 150_000).await?;

    // Act
    server.restart_in_place(false).await?;
    drop(clients);
    let mut leader = server.login("chat-team-a").await?;
    let after_crash = saved_gold(&server, |gold| gold == 200_000).await?;
    enter_the_tower(&mut leader).await?;
    saved_gold(&server, |gold| gold == 150_000).await?;
    leader.send(C2sMsg::Quit).await?;
    let _ = leader
        .receive_until_with_timeout(Duration::from_secs(5), |_| false)
        .await;
    server.restart_in_place(true).await?;
    let mut leader = server.login("chat-team-a").await?;
    let after_leaving = belongings(&mut leader).await?.1;

    // Assert
    ensure!(
        (after_crash, after_leaving) == (200_000, 150_000),
        "{after_crash} {after_leaving}"
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn whoever_lost_the_connection_before_the_restart_gets_the_fee_back_once() -> Result<()> {
    // Arrange: nobody is connected any more, but the run is still kept.
    for orderly in [true, false] {
        let Three {
            mut server,
            clients,
        } = three_in_the_tower().await?;
        saved_gold(&server, |gold| gold == 150_000).await?;
        drop(clients);
        tokio::time::sleep(Duration::from_millis(1_500)).await;

        // Act
        server.restart_in_place(orderly).await?;
        let mut leader = server.login("chat-team-a").await?;
        let told = leader.receive_until(|m| says(m, "门票5万钱已经退回")).await;
        saved_gold(&server, |gold| gold == 200_000).await?;
        let mut later = Vec::new();
        for _ in 0..2 {
            server.restart_in_place(orderly).await?;
            leader = server.login("chat-team-a").await?;
            later.push(belongings(&mut leader).await?.1);
        }

        // Assert
        told?;
        ensure!(later == [200_000; 2], "orderly {orderly}: {later:?}");
        server.shutdown().await?;
    }
    Ok(())
}

fn says(message: &S2cMsg, part: &str) -> bool {
    matches!(message, S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains(part))
}

fn map(message: &S2cMsg) -> &str {
    match message {
        S2cMsg::EnterMap { map_id, .. } => map_id,
        _ => "",
    }
}

/// 摊主甲 sells something for 5000 in an open stall.
async fn open_stall() -> Result<(ProductionServer, ProductionClient)> {
    let credentials = TestWorldCredentials::new("vending-password");
    let server = ProductionServer::spawn_with_world(STALL_WORLD, credentials).await?;
    let mut seller = server.login("vending-seller").await?;
    let commands = [
        C2sMsg::MoveItem {
            from_container: ItemContainer::Bag,
            from_slot: 0,
            to_container: ItemContainer::Sale,
            to_slot: 0,
        },
        stall(VendingCommand::SetPrice, 5_000, ""),
        stall(VendingCommand::SetAdvertisement, 0, "HAOHUO"),
        stall(VendingCommand::Start, 0, ""),
    ];
    for command in commands {
        seller.send(command).await?;
    }
    seller.receive_until(is_open).await?;
    Ok((server, seller))
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn an_open_stall_stands_again_after_a_restart_and_sells_once() -> Result<()> {
    // Arrange
    let (mut server, _old) = open_stall().await?;

    // Act
    server.restart_in_place(true).await?;
    let mut buyer = server.login("vending-buyer").await?;
    let mut seller = server.login("vending-seller").await?;
    let (inventory, seller_gold) = expect_inventory(&mut seller).await?;
    let opened = seller.receive_until(is_open).await?;
    let S2cMsg::VendingResult { seller_id, .. } = &opened else {
        anyhow::bail!("{opened:?}");
    };
    let goods = inventory.sale[0].clone().context("the goods are gone")?;
    let (bag, buyer_gold) = belongings(&mut buyer).await?;
    let buy = C2sMsg::BuyVendingItem {
        seller_id: seller_id.clone(),
        slot: 0,
        quantity: 1,
        expected_unit_price: 5_000,
    };
    buyer.send(buy.clone()).await?;
    let bought = buyer.receive_until(is_buy).await?;
    buyer.send(buy).await?;
    let again = buyer.receive_until(is_buy).await?;
    server.restart_in_place(true).await?;
    let after = belongings(&mut server.login("vending-buyer").await?).await?;
    let (inventory, sold_gold) =
        expect_inventory(&mut server.login("vending-seller").await?).await?;

    // Assert
    ensure!(goods.sale_price == 5_000, "{goods:?}");
    ensure!(
        matches!(&opened, S2cMsg::VendingResult { advertisement, .. } if advertisement == "HAOHUO"),
        "{opened:?}"
    );
    ensure!(
        is_ok(&bought) && is_ok(&again) == (goods.quantity > 1),
        "{bought:?} {again:?}"
    );
    let sold = if goods.quantity > 1 { 2 } else { 1 };
    let left = inventory.sale[0].as_ref().map_or(0, |item| item.quantity);
    ensure!(
        left + sold == goods.quantity,
        "{left} are left of {goods:?}"
    );
    let paid = 5_000 * u64::from(sold);
    ensure!(
        (after.1, sold_gold) == (buyer_gold - paid, seller_gold + paid),
        "{after:?} {sold_gold}"
    );
    let count = |things: &[(String, u16)]| -> u16 {
        let named = things.iter().filter(|(name, _)| *name == goods.name);
        named.map(|(_, quantity)| quantity).sum()
    };
    ensure!(
        count(&after.0) == count(&bag) + sold,
        "{bag:?} became {after:?}"
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_stall_stays_closed_after_a_crash_and_opens_with_one_command() -> Result<()> {
    // Arrange
    let (mut server, seller) = open_stall().await?;

    // Act
    server.restart_in_place(false).await?;
    drop(seller);
    let mut seller = server.login("vending-seller").await?;
    let (inventory, _) = expect_inventory(&mut seller).await?;
    let quiet = tokio::time::timeout(Duration::from_secs(1), seller.receive_until(is_open)).await;
    seller.send(stall(VendingCommand::Start, 0, "")).await?;
    seller.receive_until(is_open).await?;

    // Assert
    ensure!(quiet.is_err(), "it opened by itself: {quiet:?}");
    let price = inventory.sale[0].as_ref().map(|item| item.sale_price);
    ensure!(price == Some(5_000), "{price:?}");
    server.shutdown().await
}

fn is_buy(message: &S2cMsg) -> bool {
    let buy = VendingCommand::Buy;
    matches!(message, S2cMsg::VendingResult { command, .. } if *command == buy)
}

fn is_ok(message: &S2cMsg) -> bool {
    matches!(message, S2cMsg::VendingResult { ok: true, .. })
}

fn stall(command: VendingCommand, unit_price: u64, advertisement: &str) -> C2sMsg {
    C2sMsg::VendingCommand {
        command,
        target_id: String::new(),
        slot: 0,
        unit_price,
        advertisement: advertisement.into(),
    }
}

fn is_open(message: &S2cMsg) -> bool {
    let start = VendingCommand::Start;
    matches!(message, S2cMsg::VendingResult { command, ok: true, .. } if *command == start)
}
