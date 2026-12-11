//! 日志 over the production WebSocket from a web login: a monster kill, a
//! cash-shop purchase and a 欧冶子 upgrade are pushed live as
//! `S2cPlayerLogAppend`, `C2sPlayerLogRequest` pages newest first with a
//! cursor and a category filter, and the log survives a server restart.

use anyhow::{anyhow, Context, Result};
use xlqy3_shared::equipment_upgrade::EquipmentUpgradeAction;
use xlqy3_shared::models::{
    C2sMsg, ClientKind, DialogueNodeKind, DialogueResponseKind, EntityKind, ItemContainer, NpcView,
    S2cMsg, TaskPanelKind,
};
use xlqy3_shared::player_log::{PlayerLogCategory, PlayerLogKind};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

use crate::support::{ProductionClient, ProductionServer, TestWorldCredentials};

const PASSWORD: &str = "player-log-password";
const OUYEZI: &str = "entity/npc-spawn/华东/杭州城/436";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    seq: u64,
    kind: u8,
    category: u8,
    text: String,
}

fn rows(
    entries: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<p::PlayerLogEntry<'_>>>>,
) -> Vec<Row> {
    entries
        .map(|entries| {
            entries
                .iter()
                .map(|entry| Row {
                    seq: entry.seq(),
                    kind: entry.kind().0,
                    category: entry.category().0,
                    text: entry.text().unwrap_or_default().to_owned(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn append_rows(frame: &[u8]) -> Option<Vec<Row>> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    Some(rows(wrapper.msg_as_s2c_player_log_append()?.entries()))
}

/// (entries, next cursor) of a `S2cPlayerLogPage` frame.
fn page_rows(frame: &[u8]) -> Option<(Vec<Row>, u64)> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let page = wrapper.msg_as_s2c_player_log_page()?;
    Some((rows(page.entries()), page.next_before_seq()))
}

async fn wait_for_append(client: &mut ProductionClient, kind: PlayerLogKind) -> Result<Row> {
    let frame = client
        .receive_frame_until(|frame| {
            append_rows(frame).is_some_and(|rows| rows.iter().any(|row| row.kind == kind as u8))
        })
        .await
        .with_context(|| format!("no live 日志 append with {kind:?}"))?;
    Ok(append_rows(&frame)
        .and_then(|rows| rows.into_iter().find(|row| row.kind == kind as u8))
        .expect("matched append row"))
}

async fn request_page(
    client: &mut ProductionClient,
    before_seq: u64,
    limit: u16,
    category: PlayerLogCategory,
) -> Result<(Vec<Row>, u64)> {
    client
        .send(C2sMsg::PlayerLogRequest {
            before_seq,
            limit,
            category,
        })
        .await?;
    let frame = client
        .receive_frame_until(|frame| page_rows(frame).is_some())
        .await
        .context("no 日志 page answer")?;
    Ok(page_rows(&frame).expect("page frame"))
}

/// Web login that keeps the `EnterMap` (its NPC list) for the caller.
async fn web_login(
    server: &ProductionServer,
    account: &str,
    name: &str,
) -> Result<(ProductionClient, Vec<NpcView>)> {
    let mut client = server.connect().await?;
    client
        .send(C2sMsg::Login {
            account: account.into(),
            password: PASSWORD.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: ClientKind::Web,
            locale: Default::default(),
        })
        .await?;
    match client.receive().await? {
        S2cMsg::LoginOk { .. } => {}
        other => return Err(anyhow!("unexpected login reply {other:?}")),
    }
    client
        .send(C2sMsg::SelectChar { name: name.into() })
        .await?;
    match client
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?
    {
        S2cMsg::EnterMap { npcs, .. } => Ok((client, npcs)),
        _ => unreachable!(),
    }
}

fn world(id: &str, account: &str, name: &str, character: serde_json::Value) -> Result<String> {
    let mut character = character;
    character["id"] = serde_json::json!(name);
    character["name"] = serde_json::json!(name);
    Ok(serde_json::to_string(&serde_json::json!({
        "format": "xlqy-test-world",
        "id": id,
        "random_seed": 261118,
        "clock": { "kind": "controlled", "unix_ms": 1790438400000_u64 },
        "accounts": [{
            "id": account,
            "password": { "kind": "test-default" },
            "characters": [character]
        }],
        "guilds": []
    }))?)
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_web_monster_kill_is_pushed_to_the_player_log() -> Result<()> {
    // Arrange
    let source = world(
        "player-log/kill",
        "log-kill-account",
        "日志猎手",
        serde_json::json!({
            "archetype": "fresh-character",
            "profession": "taoist",
            "gender": "female",
            "level": 10,
            "ascension": 0,
            "ascension_path": "none",
            "attributes": {
                "strength": 10000, "celerity": 10000, "body": 100, "soul": 100,
                "base_points": 0, "fight_points": 0, "life_skill_points": 0
            },
            "currencies": { "gold": 10000 },
            "location": { "map": "杭州城", "x": 7200, "y": 5488 }
        }),
    )?;
    let server =
        ProductionServer::spawn_with_world(&source, TestWorldCredentials::new(PASSWORD)).await?;
    let (mut web, npcs) = web_login(&server, "log-kill-account", "日志猎手").await?;
    let monster = npcs
        .iter()
        .filter(|npc| npc.entity_kind == EntityKind::Enemy && npc.hp > 0)
        .min_by_key(|npc| u32::from(npc.x.abs_diff(7200)) + u32::from(npc.y.abs_diff(5488)))
        .context("no monster near the test spawn")?
        .clone();

    // Act
    let kill = {
        let mut found = None;
        for _ in 0..6 {
            web.send(C2sMsg::Attack {
                target_id: monster.id.clone(),
            })
            .await?;
            if let Ok(row) = wait_for_append(&mut web, PlayerLogKind::Kill).await {
                found = Some(row);
                break;
            }
        }
        found.with_context(|| format!("{} was not killed", monster.name))?
    };
    let (page, _) = request_page(&mut web, 0, 5, PlayerLogCategory::Combat).await?;

    // Assert
    anyhow::ensure!(
        kill.category == PlayerLogCategory::Combat as u8
            && kill.text.starts_with(&format!("击败了{}", monster.name)),
        "unexpected kill entry {kill:?}"
    );
    anyhow::ensure!(page.first() == Some(&kill), "kill not paged: {page:?}");
    server.shutdown().await
}

async fn buy_cash_item(web: &mut ProductionClient) -> Result<()> {
    web.send(C2sMsg::OpenShop {
        shop_id: String::new(),
        npc_id: String::new(),
        cash_menu: true,
    })
    .await?;
    let S2cMsg::DialogueNode {
        interaction_id,
        node_id,
        choices,
        ..
    } = web
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::DialogueNode {
                    kind: DialogueNodeKind::ChoiceTable,
                    ..
                }
            )
        })
        .await?
    else {
        unreachable!()
    };
    let choice = choices
        .iter()
        .find(|choice| choice.label == "符纸")
        .context("藏珍阁 has no 符纸")?;
    web.send(C2sMsg::DialogueResponse {
        interaction_id,
        node_id,
        kind: DialogueResponseKind::Choose,
        choice_id: choice.id.clone(),
        input_value: String::new(),
    })
    .await?;
    let S2cMsg::TaskPanel { value: shop_id, .. } = web
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::TaskPanel {
                    kind: TaskPanelKind::Shop,
                    ..
                }
            )
        })
        .await?
    else {
        unreachable!()
    };
    web.send(C2sMsg::BuyItem {
        shop_id,
        npc_id: String::new(),
        item_name: "土地神符".into(),
        quantity: 1,
    })
    .await?;
    web.receive_until(|message| matches!(message, S2cMsg::ShopResult { ok: true, .. }))
        .await?;
    Ok(())
}

async fn upgrade_at_ouyezi(web: &mut ProductionClient) -> Result<()> {
    web.send(C2sMsg::MoveItem {
        from_container: ItemContainer::Bag,
        from_slot: 0,
        to_container: ItemContainer::Craft,
        to_slot: 0,
    })
    .await?;
    web.send(C2sMsg::TalkToNpc {
        npc_id: OUYEZI.into(),
    })
    .await?;
    let answers = ["升级装备", "我要升级装备"];
    let preview = loop {
        match web.receive().await? {
            S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind,
                choices,
                requires_response: true,
                ..
            } => {
                let (kind, choice_id) = match kind {
                    DialogueNodeKind::Choice | DialogueNodeKind::ChoiceTable => {
                        let choice = choices
                            .iter()
                            .find(|choice| answers.contains(&choice.label.as_str()))
                            .with_context(|| format!("no 欧冶子 answer in {choices:?}"))?;
                        (DialogueResponseKind::Choose, choice.id.clone())
                    }
                    _ => (DialogueResponseKind::Continue, String::new()),
                };
                web.send(C2sMsg::DialogueResponse {
                    interaction_id,
                    node_id,
                    kind,
                    choice_id,
                    input_value: String::new(),
                })
                .await?;
            }
            S2cMsg::EquipmentUpgradePreview(preview) => break preview,
            _ => {}
        }
    };
    let target = preview.target.context("upgrade preview has no target")?;
    web.send(C2sMsg::EquipmentUpgrade {
        action: EquipmentUpgradeAction::Confirm,
        target_template_id: target.template_id,
        mode: Default::default(),
    })
    .await?;
    Ok(())
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_web_purchase_and_upgrade_are_logged_paged_and_survive_restart() -> Result<()> {
    // Arrange
    let source = world(
        "player-log/economy",
        "log-economy-account",
        "日志甲",
        serde_json::json!({
            "archetype": "fresh-character",
            "profession": "taoist",
            "gender": "male",
            "level": 90,
            "numen": 500_000_000,
            "ascension": 3,
            "currencies": { "gold": 500_000_000_u64, "item_gold": 100 },
            "location": { "map": "杭州城", "x": 9579, "y": 10951 },
            "bag": [
                { "slot": 0, "item": "雪影剑", "item_class": 3, "quality": 2, "enchant": 7, "gem_count": 1 },
                { "slot": 1, "item": "无瑕升级宝石", "quantity": 5 }
            ]
        }),
    )?;
    let server =
        ProductionServer::spawn_with_world(&source, TestWorldCredentials::new(PASSWORD)).await?;
    server.pause_clock().await?;
    let (mut web, _) = web_login(&server, "log-economy-account", "日志甲").await?;

    // Act
    buy_cash_item(&mut web).await?;
    let bought = wait_for_append(&mut web, PlayerLogKind::ShopBuy).await?;
    upgrade_at_ouyezi(&mut web).await?;
    let upgraded = wait_for_append(&mut web, PlayerLogKind::ItemTierUp).await?;
    let (newest, cursor) = request_page(&mut web, 0, 1, PlayerLogCategory::All).await?;
    let (older, _) = request_page(&mut web, cursor, 50, PlayerLogCategory::All).await?;
    let (trades, trade_cursor) = request_page(&mut web, 0, 50, PlayerLogCategory::Trade).await?;
    drop(web);
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let server = server.restart().await?;
    let (mut again, _) = web_login(&server, "log-economy-account", "日志甲").await?;
    let (recovered, _) = request_page(&mut again, 0, 50, PlayerLogCategory::All).await?;

    // Assert
    anyhow::ensure!(
        bought.text == "购买了土地神符，花费10元宝",
        "unexpected purchase entry {bought:?}"
    );
    anyhow::ensure!(
        upgraded.category == PlayerLogCategory::Upgrade as u8
            && upgraded.text.starts_with("装备升级：雪影剑→幽冥剑"),
        "unexpected upgrade entry {upgraded:?}"
    );
    anyhow::ensure!(
        newest == [upgraded.clone()] && cursor == upgraded.seq,
        "newest page {newest:?} cursor {cursor}"
    );
    anyhow::ensure!(
        older.iter().all(|row| row.seq < upgraded.seq) && older.contains(&bought),
        "older page {older:?}"
    );
    anyhow::ensure!(
        trades == [bought.clone()] && trade_cursor == 0,
        "交易 filter returned {trades:?}"
    );
    anyhow::ensure!(
        recovered.first() == Some(&upgraded) && recovered.contains(&bought),
        "log lost on restart: {recovered:?}"
    );
    server.shutdown().await
}
