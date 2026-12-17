//! 每日必成 and 装备升级 over the production WebSocket: a client that reads
//! only what 0.8.41 reads is told by system lines, the first 强化 of the day
//! succeeds at an eighth of the original 元神, the second one is an ordinary
//! one, the day survives a restart, and 60→70 charges the star gap only.

use anyhow::{Context, Result};
use xlqy3_shared::equipment_upgrade::EquipmentUpgradePreview;
use xlqy3_shared::models::{
    C2sMsg, CraftPhase, DialogueNodeKind, DialogueResponseKind, ItemContainer, S2cMsg,
};

use crate::support::{ProductionClient, ProductionServer, TestWorldCredentials};

const OUYEZI: &str = "entity/npc-spawn/华东/杭州城/436";
/// `C2sCraft.action` of the 强化 confirm.
const ENHANCE: u8 = 21;

/// 欧冶子 → 升级装备: the window's first preview and the system lines before
/// and just after it.
async fn open_workshop(
    client: &mut ProductionClient,
) -> Result<(EquipmentUpgradePreview, Vec<String>)> {
    client
        .send(C2sMsg::TalkToNpc {
            npc_id: OUYEZI.into(),
        })
        .await?;
    let answers = ["升级装备", "我要升级装备"];
    let mut lines = Vec::new();
    let preview = loop {
        match client.receive().await? {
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
                client
                    .send(C2sMsg::DialogueResponse {
                        interaction_id,
                        node_id,
                        kind,
                        choice_id,
                        input_value: String::new(),
                    })
                    .await?;
            }
            S2cMsg::Chat { text, .. } => lines.push(text),
            S2cMsg::EquipmentUpgradePreview(preview) => break preview,
            _ => {}
        }
    };
    // The line follows the preview in the same batch.
    while let Ok(message) =
        tokio::time::timeout(std::time::Duration::from_millis(500), client.receive()).await
    {
        if let S2cMsg::Chat { text, .. } = message? {
            lines.push(text);
        }
    }
    Ok((preview, lines))
}

/// One 强化 as every client sends it: 元神 left, the star after it, and the
/// lines it produced.
async fn enhance_once(client: &mut ProductionClient) -> Result<(i32, u8, Vec<String>)> {
    client
        .send(C2sMsg::Craft {
            action: ENHANCE,
            recipe: String::new(),
            quantity: 1,
        })
        .await?;
    let (mut numen, mut star, mut lines) = (None, None, Vec::new());
    while let Ok(message) =
        tokio::time::timeout(std::time::Duration::from_secs(2), client.receive()).await
    {
        match message? {
            S2cMsg::CraftResult {
                phase: CraftPhase::Completed,
                numen: left,
                ..
            } => numen = Some(left),
            S2cMsg::Inventory { inv, .. } => {
                star = inv.craft[0].as_ref().map(|item| item.enchant);
            }
            S2cMsg::Chat { text, .. } => lines.push(text),
            _ => {}
        }
    }
    Ok((
        numen.context("强化 sent no result")?,
        star.context("强化 sent no item")?,
        lines,
    ))
}

fn names_sure(lines: &[String]) -> usize {
    lines
        .iter()
        .filter(|line| line.contains("每日必成"))
        .count()
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_first_enhancement_of_the_day_succeeds_is_announced_and_stays_used() -> Result<()>
{
    // Arrange: a 60级神器 at +6, whose ordinary rate is 60%.
    const NUMEN: i32 = 1_000_000;
    let world = serde_json::json!({
        "format": "xlqy-test-world",
        "id": "crafting/daily-sure-success",
        "random_seed": 241116,
        "clock": { "kind": "controlled", "unix_ms": 1788048000000_u64 },
        "accounts": [{
            "id": "sure-account",
            "password": { "kind": "test-default" },
            "characters": [{
                "id": "sure-player",
                "name": "必成甲",
                "archetype": "fresh-character",
                "profession": "taoist",
                "gender": "male",
                "level": 90,
                "numen": NUMEN,
                "ascension": 3,
                "currencies": { "gold": 100_000_000_u64 },
                "location": { "map": "杭州城", "x": 9579, "y": 10951 },
                "bag": [
                    {
                        "slot": 0, "item": "霜冥刃", "item_class": 4,
                        "quality": 2, "enchant": 6
                    },
                    { "slot": 1, "item": "强化宝石", "quantity": 60 }
                ]
            }]
        }],
        "guilds": []
    });
    let server = ProductionServer::spawn_with_world(
        &serde_json::to_string(&world)?,
        TestWorldCredentials::new("daily-sure-password"),
    )
    .await?;
    server.pause_clock().await?;
    let mut client = server.login("sure-player").await?;
    client
        .send(C2sMsg::MoveItem {
            from_container: ItemContainer::Bag,
            from_slot: 0,
            to_container: ItemContainer::Craft,
            to_slot: 0,
        })
        .await?;

    // Act
    let (before, told_before) = open_workshop(&mut client).await?;
    let (numen_sure, star_sure, told_after) = enhance_once(&mut client).await?;
    let (numen_second, star_second, told_second) = enhance_once(&mut client).await?;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let server = server.restart().await?;
    server.pause_clock().await?;
    let mut again = server.login("sure-player").await?;
    let (after, told_again) = open_workshop(&mut again).await?;

    // Assert
    let table = before.enhance.context("the preview has no 强化 table")?;
    anyhow::ensure!(
        table.sure_available && names_sure(&told_before) == 1,
        "{table:?} {told_before:?}"
    );
    anyhow::ensure!(
        names_sure(&told_after) == 1 && told_after.iter().any(|line| line.contains("强化成功")),
        "the sure success must say so: {told_after:?}"
    );
    // factor × level × class of +6 → +7 and +7 → +8, divided by 8.
    anyhow::ensure!(numen_sure == NUMEN - 70 * 60 * 4 / 8, "{numen_sure}");
    anyhow::ensure!(
        numen_second == numen_sure - 80 * 60 * 4 / 8,
        "{numen_second}"
    );
    anyhow::ensure!(names_sure(&told_second) == 0, "{told_second:?}");
    let table = after.enhance.context("the preview has no 强化 table")?;
    anyhow::ensure!(
        !table.sure_available && names_sure(&told_again) == 0,
        "{table:?} {told_again:?}"
    );
    anyhow::ensure!(star_sure == 7, "{star_sure}");
    anyhow::ensure!(
        (7..=8).contains(&star_second),
        "a failure at +7 loses nothing: {star_second}"
    );
    server.shutdown().await
}
