//! 坐骑首领 (owner request 2026-12-28) against the production server: the boss
//! stands where it stood before the restart, a character kills it, holds the
//! mount, wears it, and a 坐骑炼神符 makes a 神器 of a 仙器 one.

use std::time::Duration;

use anyhow::{bail, ensure, Context, Result};
use rusqlite::{params, Connection};
use xlqy3_shared::models::{ActionResultKind, C2sMsg, Inventory, ItemContainer, ItemSlot, S2cMsg};

use crate::support::{ProductionClient, ProductionServer, TestWorldCredentials};

const WORLD: &str =
    include_str!("../../../test-world/tests/fixtures/character-inventory-browser.world.json");
const PASSWORD: &str = "mount-bosses-password";
const ACCOUNT: &str = "character-inventory-account";
const CHARACTER: &str = "人物背包甲";
const MOUNT_KIND: u8 = 7;
const MOUNT_SLOT: usize = 8;
const TALISMAN: &str = "坐骑炼神符";
/// Id, name, map and one place of each, as `data/v3/world_bosses.json` has it.
const BOSSES: [(&str, &str, &str, [u16; 2]); 3] = [
    (
        "mount_boss_tiantai",
        "天台衔云蜂王",
        "天台山",
        [20_384, 5_904],
    ),
    (
        "mount_boss_wuxing",
        "五行追风隼王",
        "五行山东",
        [8_864, 6_416],
    ),
    (
        "mount_boss_taishan",
        "泰山御风蝶尊",
        "泰山",
        [20_640, 8_720],
    ),
];
/// 15 of 100 are 仙器: that none comes in so many is one in four hundred.
const MOST_KILLS: usize = 37;

/// The world with a clock that runs, for what a boss gives comes into the bag
/// with the next second, and a talisman in the bag.
fn world() -> Result<String> {
    let mut world: serde_json::Value = serde_json::from_str(WORLD)?;
    world["clock"] = serde_json::json!({"kind": "system"});
    let bag = world
        .pointer_mut("/accounts/0/characters/0/bag")
        .and_then(|bag| bag.as_array_mut());
    let talisman = serde_json::json!({"slot": 1, "item": TALISMAN, "quantity": 1});
    bag.context("the bag of the world")?.push(talisman);
    Ok(world.to_string())
}

/// The save with only this boss alive and the character beside it.
fn put_beside(server: &ProductionServer, boss: usize) -> Result<()> {
    let (id, _, map, [x, y]) = BOSSES[boss];
    let mut data = server
        .stored_player_envelope(ACCOUNT, CHARACTER)?
        .context("the character")?;
    let player = &mut data["player"];
    (player["map"], player["x"], player["y"]) = (map.into(), (x - 64).into(), y.into());
    player["level"] = 95.into();
    // The fight itself is measured by tools/play_sim.sh boss-mount.
    for attribute in ["strength", "celerity", "body", "soul"] {
        player[attribute] = 200_000.into();
    }
    player["life"] = 1_000_000.into();
    server.replace_stored_player_envelope(ACCOUNT, CHARACTER, &data)?;
    let file = server.storage_url.strip_prefix("sqlite://");
    let save = Connection::open(file.context("storage url")?)?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    save.execute(
        "INSERT OR REPLACE INTO kept_bosses VALUES (?1, 1, ?2, ?3, 0, ?4)",
        params![id, x, y, i64::try_from(now.as_millis())?],
    )?;
    Ok(())
}

/// The mounts in the bag and their places. What a client gets has 特殊属性
/// only as text; `stored` has them.
fn mounts(inventory: &Inventory) -> Vec<(usize, ItemSlot)> {
    let places = inventory.bag.iter().enumerate();
    let held = places.filter_map(|(place, item)| Some((place, item.clone()?)));
    held.filter(|(_, item)| item.kind == MOUNT_KIND).collect()
}

fn looks(item: &ItemSlot) -> (&str, i32, i32, u32) {
    (
        &item.name,
        item.item_class,
        item.quality,
        item.appearance_flags,
    )
}

fn stored(server: &ProductionServer) -> Result<Inventory> {
    let data = server.stored_player_envelope(ACCOUNT, CHARACTER)?;
    let data = data.context("the character")?;
    Ok(serde_json::from_value(data["player"]["inventory"].clone())?)
}

async fn enter(server: &ProductionServer) -> Result<ProductionClient> {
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
    client
        .receive_until(|message| matches!(message, S2cMsg::LoginOk { .. }))
        .await?;
    let name = CHARACTER.into();
    client.send(C2sMsg::SelectChar { name }).await?;
    Ok(client)
}

/// Strikes the boss until it is dead and its mount lies in the bag.
/// `before` lie there already.
async fn kill(
    client: &mut ProductionClient,
    boss: usize,
    before: usize,
) -> Result<(Inventory, Vec<String>)> {
    let (id, name, map, _) = BOSSES[boss];
    let target = format!("v3_boss_{id}");
    let (mut named, mut dead) = (false, false);
    let mut told = Vec::new();
    let mut blow = tokio::time::interval(Duration::from_millis(1_100));
    let end = tokio::time::Instant::now() + Duration::from_secs(60);
    let mut refusals = Vec::new();
    while tokio::time::Instant::now() < end {
        let message = tokio::select! {
            message = client.receive() => match message {
                Ok(message) => message,
                // Nothing to tell for a while.
                Err(error) if error.to_string().contains("timed out") => continue,
                Err(error) => return Err(error),
            },
            _ = blow.tick(), if !dead && named => {
                client.send(C2sMsg::CombatObject { map_id: map.into(), target_id: target.clone() }).await?;
                client.send(C2sMsg::Attack { target_id: target.clone() }).await?;
                continue;
            }
        };
        match message {
            S2cMsg::Inventory { inv, .. } => {
                if mounts(&inv).len() > before {
                    ensure!(dead, "a mount before the boss was dead");
                    return Ok((inv, told));
                }
            }
            S2cMsg::EnterMap { npcs, .. } => {
                let there = npcs.iter().find(|npc| npc.id == target);
                let there = there.with_context(|| format!("{name} is not on {map}"))?;
                ensure!(there.name == name, "the client is told {}", there.name);
                named = true;
            }
            S2cMsg::NpcDied { id, .. } if id == target => dead = true,
            S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains(name) => {
                told.push(text)
            }
            S2cMsg::ActionResult {
                result: ActionResultKind::Rejected,
                reason,
                ..
            } => refusals.push(reason),
            _ => {}
        }
    }
    bail!("{name}: no mount; there {named}, dead {dead}, told {told:?}, refusals {refusals:?}")
}

/// The save of the character who left with `item` in it, worn or not.
async fn saved(server: &ProductionServer, item: &ItemSlot, worn: bool) -> Result<ItemSlot> {
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let inventory = stored(server)?;
        let on = inventory.equip[MOUNT_SLOT].clone();
        let held = mounts(&inventory).into_iter().map(|(_, item)| item);
        let craft = inventory.craft.iter().flatten().cloned();
        let places: Vec<_> = if worn {
            on.into_iter().collect()
        } else {
            held.chain(craft).collect()
        };
        if let Some(found) = places.into_iter().find(|there| looks(there) == looks(item)) {
            // The logout has ended too.
            tokio::time::sleep(Duration::from_secs(3)).await;
            return Ok(found);
        }
    }
    bail!("the save does not have {item:?}")
}

/// The bag once `command` has done what `done` looks for.
async fn inventory_after(
    client: &mut ProductionClient,
    command: C2sMsg,
    done: impl Fn(&Inventory) -> bool,
) -> Result<Inventory> {
    let what = format!("{command:?}");
    client.send(command).await?;
    let message = client
        .receive_until(|message| matches!(message, S2cMsg::Inventory { inv, .. } if done(inv)))
        .await
        .context(what)?;
    match message {
        S2cMsg::Inventory { inv, .. } => Ok(inv),
        _ => unreachable!(),
    }
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_mount_bosses_give_mounts_to_wear_and_to_refine() -> Result<()> {
    // Arrange
    let mut server =
        ProductionServer::spawn_with_world(&world()?, TestWorldCredentials::new(PASSWORD)).await?;

    for round in 0..MOST_KILLS {
        // Act: the next boss after a restart, all three and then until a 仙器.
        let boss = round % BOSSES.len();
        put_beside(&server, boss)?;
        server = server.restart().await?;
        let before = mounts(&stored(&server)?);
        let mut client = enter(&server).await?;
        let (inventory, told) = kill(&mut client, boss, before.len())
            .await
            .with_context(|| format!("kill {round}"))?;

        // Assert: one more, as good as promised, and everybody hears of it.
        let mut new = mounts(&inventory);
        new.retain(|(place, _)| !before.iter().any(|(held, _)| held == place));
        ensure!(new.len() == 1, "{new:?}");
        let (place, mount) = new.remove(0);
        println!(
            "{round} {}: {} class {}",
            BOSSES[boss].1, mount.name, mount.item_class
        );
        ensure!(
            matches!(mount.item_class, 2 | 3) && mount.quality == 4 && !mount.bound,
            "{mount:?}"
        );
        ensure!(
            told.iter().any(|line| line.contains("【坐骑首领击杀】")),
            "{told:?}"
        );

        // Act: he puts it on and leaves.
        let bag_slot = u16::try_from(place)?;
        let worn = inventory_after(&mut client, C2sMsg::Equip { bag_slot }, |inventory| {
            let on = inventory.equip[MOUNT_SLOT].as_ref();
            on.is_some_and(|on| looks(on) == looks(&mount))
        })
        .await?;
        drop(client);

        // Assert: it is on, and so it is saved.
        let on = worn.equip[MOUNT_SLOT]
            .as_ref()
            .context("no mount is worn")?;
        ensure!(looks(on) == looks(&mount), "{on:?}");
        let kept = saved(&server, &mount, true).await?;
        ensure!(matches!(kept.innate_affixes.len(), 1 | 2), "{kept:?}");
        if round + 1 < BOSSES.len() || mount.item_class != 3 {
            continue;
        }

        // Act: the 仙器 one into the 生活技能栏, and the talisman.
        let mut client = enter(&server).await?;
        client
            .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
            .await?;
        let equip_slot = MOUNT_SLOT as u8;
        let off = inventory_after(&mut client, C2sMsg::Unequip { equip_slot }, |inventory| {
            inventory.equip[MOUNT_SLOT].is_none()
        })
        .await?;
        let held = mounts(&off);
        let from = held.iter().find(|(_, item)| looks(item) == looks(&mount));
        let bench = inventory_after(
            &mut client,
            C2sMsg::MoveItem {
                from_container: ItemContainer::Bag,
                from_slot: u16::try_from(
                    from.with_context(|| format!("not in the bag: {held:?}"))?.0,
                )?,
                to_container: ItemContainer::Craft,
                to_slot: 0,
            },
            |inventory| inventory.craft[0].is_some(),
        )
        .await?;
        let mut bag = bench.bag.iter();
        let talisman = bag.position(|item| item.as_ref().is_some_and(|item| item.name == TALISMAN));
        client
            .send(C2sMsg::UseItem {
                container: ItemContainer::Bag,
                slot: u16::try_from(talisman.context("no talisman")?)?,
            })
            .await?;
        let refined = client
            .receive_until(|message| {
                matches!(message, S2cMsg::Inventory { inv, .. }
                    if inv.craft[0].as_ref().is_some_and(|item| item.item_class == 4))
            })
            .await?;
        drop(client);

        // Assert: a 神器 that kept its special attributes, for one talisman.
        let S2cMsg::Inventory { inv, .. } = refined else {
            unreachable!()
        };
        let refined = inv.craft[0].as_ref().context("the mount")?;
        ensure!(refined.name == mount.name, "{refined:?}");
        let left = inv.bag.iter().flatten();
        ensure!(left.filter(|item| item.name == TALISMAN).count() == 0);
        let divine = saved(&server, refined, false).await?;
        ensure!(divine.innate_affixes == kept.innate_affixes, "{divine:?}");
        println!(
            "{TALISMAN}: {} class {} {:?}",
            divine.name, divine.item_class, divine.innate_affixes
        );
        return server.shutdown().await;
    }
    bail!("no 仙器 in {MOST_KILLS} kills")
}
