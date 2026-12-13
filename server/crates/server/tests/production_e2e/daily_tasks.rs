//! 每日任务 v2 over the production FlatBuffers WebSocket
//! (`docs/design/daily-tasks-v2.md` §7): a new level-1 character picks the
//! 挖矿 task, mines ten, hands them in (a double click charges once), comes
//! back after a server restart, picks the 自选奖励 and opens the first chest.

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{anyhow, ensure, Context, Result};
use xlqy3_shared::afk::{AfkAction, AfkRequest, AfkResult, AfkStatus, DailyKind, DailyTasksView};
use xlqy3_shared::models::{
    ActionKind, ActionResultKind, C2sMsg, EntityInteraction, Inventory, S2cMsg,
};
use xlqy3_shared::welfare::{WelfareAction, WelfareStatus};

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/daily-tasks.world.json");
const ACCOUNT: &str = "daily-tasks-account";
const PLAYER: &str = "daily-tasks-player";
const MAP: &str = "杭州城";
const SPOT: (u16, u16) = (10_144, 10_576);
const REQUIRED: u32 = 10;

async fn afk(client: &mut ProductionClient, request: AfkRequest) -> Result<AfkStatus> {
    client.send(C2sMsg::AfkRequest { request }).await?;
    client.receive_frame(xlqy3_shared::afk::codec::decode_status_frame).await
}

async fn welfare(client: &mut ProductionClient, action: WelfareAction) -> Result<WelfareStatus> {
    client.send(C2sMsg::WelfareRequest { action, tier: 0, key: String::new() }).await?;
    client.receive_frame(xlqy3_shared::welfare::codec::decode_status_frame).await
}

fn daily(status: &AfkStatus) -> Result<&DailyTasksView> {
    status.daily.as_ref().context("the status has no 每日任务")
}

fn command(action: AfkAction, index: usize, option: u8, revision: u32) -> AfkRequest {
    AfkRequest { action, index: index as u8, option, revision, ..AfkRequest::default() }
}

fn count(inventory: &Inventory, name: &str) -> u32 {
    let stacks = inventory.bag.iter().flatten().filter(|item| item.name == name);
    stacks.map(|item| u32::from(item.quantity)).sum()
}

/// Place dig node `index` under the character; returns its entity id.
async fn place_node(server: &ProductionServer, index: usize) -> Result<String> {
    server.debug_resource_showcase(MAP, SPOT, "dig", index).await?;
    Ok(format!("entity/npc-spawn/debug-resource-showcase/dig/{index:03}"))
}

/// Mine until `REQUIRED` of `material` came out, trying the nodes in turn.
async fn mine(server: &ProductionServer, client: &mut ProductionClient, material: &str) -> Result<()> {
    for index in 0..4 {
        let mut mined = 0;
        for attempt in 0..120 {
            if mined == 0 && attempt == 20 {
                break;
            }
            let node = place_node(server, index).await?;
            mined += u32::from(dig(server, client, &node).await?.as_deref() == Some(material));
            if mined == REQUIRED {
                return Ok(());
            }
        }
    }
    Err(anyhow!("no {REQUIRED} {material} in the first four nodes"))
}

/// One five-second dig; `Some(item)` when it found something.
async fn dig(server: &ProductionServer, client: &mut ProductionClient, node: &str) -> Result<Option<String>> {
    client
        .send(C2sMsg::ResourceAction { npc_id: node.into(), interaction: EntityInteraction::Dig })
        .await?;
    let own = |message: &S2cMsg| {
        matches!(message, S2cMsg::ActionResult { kind: ActionKind::Interact, target_id, .. } if target_id == node)
    };
    let started = client.receive_until(own).await.context("dig start")?;
    ensure!(
        matches!(started, S2cMsg::ActionResult { result: ActionResultKind::Accepted, .. }),
        "digging refused: {started:?}"
    );
    server.advance_clock(5_000).await?;
    let S2cMsg::ActionResult { result, item_name, .. } = client.receive_until(own).await.context("dig end")? else {
        unreachable!()
    };
    Ok((result == ActionResultKind::Hit).then_some(item_name))
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_daily_hand_in_pays_once_and_its_pick_survives_a_restart() -> Result<()> {
    // Arrange: a new character picks the 挖矿 hand-in of its five options.
    let server = ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    server.pause_clock().await?;
    let mut client = server.login(PLAYER).await?;
    let offered = afk(&mut client, AfkRequest::default()).await?;
    let options = daily(&offered)?;
    ensure!(options.tasks.len() == 5 && options.picks == 3, "options: {options:?}");
    let index = options
        .tasks
        .iter()
        .position(|task| task.kind == DailyKind::Deliver && task.skill == "挖矿")
        .with_context(|| format!("no 挖矿 option: {:?}", options.tasks))?;
    let material = options.tasks[index].target.clone();
    let chosen =
        afk(&mut client, command(AfkAction::ChooseDaily, index, 0, options.revision)).await?;
    ensure!(chosen.result == AfkResult::Ok, "choose: {}", chosen.message);
    mine(&server, &mut client, &material).await?;

    // Act: hand in twice with the revision of one screen (a double click).
    let deliver = command(AfkAction::DeliverDaily, index, 0, daily(&chosen)?.revision);
    client.send(C2sMsg::AfkRequest { request: deliver }).await?;
    client
        .receive_until(|m| matches!(m, S2cMsg::Inventory { inv, .. } if count(inv, &material) == 0))
        .await
        .context("the ten materials leave the bag")?;
    let delivered =
        client.receive_frame(xlqy3_shared::afk::codec::decode_status_frame).await?;
    let repeated = afk(&mut client, deliver).await?;
    drop(client);
    // The fixed reward (15,000 仙币) is in the save before the process ends.
    server.wait_for_player_field(ACCOUNT, "每日任务甲", "gold", 15_000).await?;
    let server = server.restart().await?;
    let mut client = server.login(PLAYER).await?;
    let back = afk(&mut client, AfkRequest::default()).await?;
    let pick = command(AfkAction::PickDailyReward, 1, 0, daily(&back)?.revision);
    client.send(C2sMsg::AfkRequest { request: pick }).await?;
    client
        .receive_until(|m| matches!(m, S2cMsg::Inventory { inv, .. } if count(inv, "强化宝石") == 2))
        .await
        .context("the picked 强化宝石×2 enters the bag")?;
    let picked = client.receive_frame(xlqy3_shared::afk::codec::decode_status_frame).await?;
    let claimed = welfare(&mut client, WelfareAction::ClaimChest).await?;
    server.shutdown().await?;

    // Assert
    ensure!(delivered.result == AfkResult::Ok, "deliver: {}", delivered.message);
    ensure!(daily(&delivered)?.tasks[index].completed && daily(&delivered)?.deliver_picks == 1);
    ensure!(repeated.result == AfkResult::Rejected, "the double click paid: {}", repeated.message);
    ensure!(daily(&back)?.deliver_picks == 1, "the pick survives the restart");
    ensure!(picked.result == AfkResult::Ok, "pick: {}", picked.message);
    ensure!(daily(&picked)?.deliver_picks == 0);
    ensure!(claimed.points == 35, "活跃度 {}", claimed.points);
    ensure!(claimed.chests[0].claimed, "first chest: {}", claimed.message);
    Ok(())
}
