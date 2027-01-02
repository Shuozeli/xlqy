//! The life skill 炼丹 against the production server, from the vein to the
//! pill: the stone that a recipe takes since 2026-12-28 is mined with just the
//! 采矿 rank its vein asks for, put into the box with the other materials,
//! and the pill arrives. Each character lacks one piece of that stone.

use anyhow::{ensure, Context, Result};
use xlqy3_shared::models::{
    ActionKind, ActionResultKind, C2sMsg, CraftPhase, EntityInteraction, Inventory, ItemContainer,
    S2cMsg,
};

use crate::support::{ProductionClient, ProductionServer, TestWorldCredentials};

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/life-alchemy.world.json");
const ALCHEMY: u8 = 8;
/// A vein gives something six times before it moves.
const SWINGS: usize = 6;

/// How many `name` lie in the ordinary bag.
fn held(inventory: &Inventory, name: &str) -> u16 {
    let pieces = inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| item.name == name);
    pieces.map(|item| item.quantity).sum()
}

/// Work the vein until the bag holds `amount` of `stone`; the bag after it.
async fn mine(
    server: &ProductionServer,
    client: &mut ProductionClient,
    vein: &str,
    (stone, amount): (&str, u16),
) -> Result<Inventory> {
    for _ in 0..SWINGS {
        client
            .send(C2sMsg::ResourceAction {
                npc_id: vein.into(),
                interaction: EntityInteraction::Dig,
            })
            .await?;
        let answers = |message: &S2cMsg| {
            matches!(
                message,
                S2cMsg::ActionResult {
                    kind: ActionKind::Interact,
                    ..
                }
            )
        };
        let S2cMsg::ActionResult { result, reason, .. } = client.receive_until(answers).await?
        else {
            unreachable!()
        };
        ensure!(result == ActionResultKind::Accepted, "{vein}: {reason}");
        server.advance_clock(5_000).await?;
        let done = |message: &S2cMsg| {
            matches!(
                message,
                S2cMsg::ActionResult {
                    kind: ActionKind::Interact,
                    result: ActionResultKind::Hit | ActionResultKind::Miss,
                    ..
                }
            )
        };
        let S2cMsg::ActionResult { result, .. } = client.receive_until(done).await? else {
            unreachable!()
        };
        if result == ActionResultKind::Miss {
            continue;
        }
        let is_bag = |message: &S2cMsg| matches!(message, S2cMsg::Inventory { .. });
        let S2cMsg::Inventory { inv, .. } = client.receive_until(is_bag).await? else {
            unreachable!()
        };
        if held(&inv, stone) == amount {
            return Ok(inv);
        }
    }
    anyhow::bail!("{vein} gave no {stone} in {SWINGS} swings")
}

/// Put everything of `materials` into the box and make one `recipe`.
async fn make(
    server: &ProductionServer,
    client: &mut ProductionClient,
    bag: &Inventory,
    materials: &[(&str, u16)],
    recipe: &str,
) -> Result<S2cMsg> {
    for (place, (name, _)) in materials.iter().enumerate() {
        let from = bag
            .bag
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|item| item.name == *name))
            .with_context(|| format!("no {name} in the bag"))?;
        client
            .send(C2sMsg::MoveItem {
                from_container: ItemContainer::Bag,
                from_slot: from as u16,
                to_container: ItemContainer::Craft,
                to_slot: place as u16,
            })
            .await?;
    }
    client
        .send(C2sMsg::Craft {
            discard_guard: 0,
            action: ALCHEMY,
            recipe: recipe.into(),
            quantity: 1,
        })
        .await?;
    client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::CraftResult {
                    phase: CraftPhase::Pending,
                    ok: true,
                    ..
                }
            )
        })
        .await?;
    server.advance_clock(3_000).await?;
    client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::CraftResult {
                    phase: CraftPhase::Completed,
                    ..
                }
            )
        })
        .await
}

async fn from_the_vein_to_the_pill(
    character: &str,
    vein: &str,
    stone: (&str, u16),
    materials: &[(&str, u16)],
    recipe: &str,
) -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("alchemy-password"))
            .await?;
    server.pause_clock().await?;
    let mut client = server.login(character).await?;

    // Act
    let vein = format!("entity/npc-spawn/population/{vein}");
    let bag = mine(&server, &mut client, &vein, stone).await?;
    let made = make(&server, &mut client, &bag, materials, recipe).await?;
    let is_bag = |message: &S2cMsg| matches!(message, S2cMsg::Inventory { .. });
    let after = client.receive_until(is_bag).await?;

    // Assert
    let S2cMsg::CraftResult {
        ok,
        output,
        consumed,
        reason,
        ..
    } = made
    else {
        unreachable!()
    };
    ensure!(ok && output == recipe, "{recipe}: {reason}");
    ensure!(consumed.len() == materials.len(), "{consumed:?}");
    let S2cMsg::Inventory { inv, .. } = after else {
        unreachable!()
    };
    let pill = inv.cursor.as_ref().context("a pill in the hand")?;
    ensure!(pill.name == recipe && pill.quantity == 1, "{pill:?}");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_yiyuan_pill_takes_a_mined_mica_stone() -> Result<()> {
    from_the_vein_to_the_pill(
        "alchemy-first",
        "衡山/六级灵石/0013",
        ("云母石", 2),
        &[
            ("硝石", 4),
            ("阳起石", 1),
            ("云母石", 2),
            ("雄黄", 1),
            ("金牙石", 1),
            ("炭石", 2),
        ],
        "益元丹",
    )
    .await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_qicai_pill_takes_a_mined_goldtooth_stone() -> Result<()> {
    from_the_vein_to_the_pill(
        "alchemy-second",
        "衡山/六级灵石/0031",
        ("金牙石", 2),
        &[
            ("硝石", 4),
            ("土灵石", 1),
            ("火灵石", 2),
            ("水灵石", 1),
            ("木灵石", 1),
            ("金牙石", 2),
        ],
        "七彩金丹",
    )
    .await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_wuse_pill_takes_a_mined_yangqi_stone() -> Result<()> {
    from_the_vein_to_the_pill(
        "alchemy-third",
        "衡山山洞/七级灵石/0080",
        ("阳起石", 1),
        &[
            ("硝石", 5),
            ("土灵石", 2),
            ("水灵石", 1),
            ("木灵石", 1),
            ("火灵石", 1),
            ("金灵石", 2),
            ("阳起石", 1),
        ],
        "五色仙石丹",
    )
    .await
}
