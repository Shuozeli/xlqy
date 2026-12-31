//! What owners want a pet for (owner request 2026-12-25), over the production
//! FlatBuffers WebSocket: they click a monster, hit it and walk away. The pet
//! stays on the monster, and the monster's blows go to the pet.

use std::time::Duration;

use anyhow::{ensure, Context, Result};
use tokio::time::Instant;
use xlqy3_shared::models::{ActionKind, ActionResultKind, C2sMsg, S2cMsg};

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/divine-pet-regen.world.json");
const MAP: &str = "杭州城";
const START: (u16, u16) = (8142, 7777);
/// Sturdy and not too strong: neither side falls during the test.
const MONSTER: &str = "战魔将军";
const MONSTER_ID: &str = "entity/npc-spawn/debug-combat-showcase/战魔将军/000";

#[derive(Default)]
struct Blows {
    pet: String,
    on_pet: u32,
    on_owner: u32,
    from_pet: u32,
    ended: Option<String>,
}

impl Blows {
    fn apply(&mut self, message: S2cMsg) {
        match message {
            S2cMsg::NpcSpawned { npc } | S2cMsg::NpcChanged { npc }
                if npc.spawn_id.starts_with("pet/神兽回血甲") =>
            {
                self.pet = npc.id;
            }
            S2cMsg::ActionResult {
                kind: ActionKind::BasicAttack | ActionKind::Skill,
                result: ActionResultKind::Hit | ActionResultKind::Miss,
                actor_id,
                target_id,
                ..
            } => {
                if actor_id == self.pet && target_id == MONSTER_ID {
                    self.from_pet += 1;
                } else if actor_id == MONSTER_ID && target_id == self.pet {
                    self.on_pet += 1;
                } else if actor_id == MONSTER_ID {
                    self.on_owner += 1;
                }
            }
            S2cMsg::NpcDied { id, .. } if id == MONSTER_ID || id == self.pet => {
                self.ended = Some(id);
            }
            _ => {}
        }
    }
}

/// The owner, and a second player who stays beside the monster: a client is
/// not told of blows far from it, so only the bystander sees the whole fight.
struct Scene {
    owner: ProductionClient,
    bystander: ProductionClient,
    /// What the owner's client is told.
    owner_saw: Blows,
    /// What the bystander's client is told.
    seen: Blows,
}

async fn hear(client: &mut ProductionClient, blows: &mut Blows, until: Instant) -> Result<()> {
    while let Ok(message) = tokio::time::timeout_at(until, client.receive()).await {
        blows.apply(message?);
    }
    Ok(())
}

impl Scene {
    async fn watch(&mut self, wait: Duration) -> Result<()> {
        let until = Instant::now() + wait;
        let (owner, bystander) = tokio::join!(
            hear(&mut self.owner, &mut self.owner_saw, until),
            hear(&mut self.bystander, &mut self.seen, until),
        );
        owner.and(bystander)
    }
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_pet_keeps_the_monster_while_its_owner_walks_away() -> Result<()> {
    // Arrange: the monster stands beside the owner, who clicks it and hits it.
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let mut owner = server.login("divine-pet-regen-player").await?;
    let S2cMsg::StateUpdate { speed, .. } = owner
        .receive_until(|message| matches!(message, S2cMsg::StateUpdate { .. }))
        .await?
    else {
        unreachable!()
    };
    let mut scene = Scene {
        owner,
        bystander: server.login("immortal-pet-regen-player").await?,
        owner_saw: Blows::default(),
        seen: Blows::default(),
    };
    scene.watch(Duration::from_secs(3)).await?;
    ensure!(!scene.seen.pet.is_empty(), "the pet never appeared");
    // The showcase grid starts 392 px left of its origin.
    server
        .debug_combat_showcase(MAP, MONSTER, START.0 + 392 - 128, START.1)
        .await?;
    scene
        .owner
        .send(C2sMsg::CombatObject {
            map_id: MAP.into(),
            target_id: MONSTER_ID.into(),
        })
        .await?;
    scene
        .owner
        .send(C2sMsg::Attack {
            target_id: MONSTER_ID.into(),
        })
        .await?;
    scene.watch(Duration::from_secs(4)).await?;
    ensure!(scene.seen.from_pet > 0, "the pet never struck the monster");

    // Act: the owner clicks the ground and walks far beyond the 400 x 300 at
    // which a pet used to drop its monster.
    scene
        .owner
        .send(C2sMsg::CombatObject {
            map_id: MAP.into(),
            target_id: String::new(),
        })
        .await?;
    scene
        .owner
        .send(C2sMsg::PathRequest {
            request_id: 1,
            map: MAP.into(),
            start_x: START.0,
            start_y: START.1,
            end_x: START.0 + 1_024,
            end_y: START.1 + 256,
            mounted: false,
            strict_source: false,
        })
        .await?;
    let path = scene
        .owner
        .receive_path_reply(1)
        .await?
        .context("no path")?;
    let end = *path.last().context("an empty path")?;
    scene
        .owner
        .send(C2sMsg::Run {
            x: START.0,
            y: START.1,
            dest_x: end.0 as u16,
            dest_y: end.1 as u16,
            speed,
        })
        .await?;
    let mut from = START;
    for &(x, y) in &path {
        let to = (x as u16, y as u16);
        // 25 steps a second: twice the speed across, the speed down.
        let steps = (from.0.abs_diff(to.0) / (u16::from(speed) * 2))
            .max(from.1.abs_diff(to.1) / u16::from(speed));
        let walk = Duration::from_millis(40 * u64::from(steps + 1));
        scene.watch(walk).await?;
        scene
            .owner
            .send(C2sMsg::Move {
                dest_x: to.0,
                dest_y: to.1,
            })
            .await?;
        from = to;
    }
    scene
        .owner
        .send(C2sMsg::Stand {
            x: from.0,
            y: from.1,
            direction: 6,
            appearance_action: 0,
            contact_name: String::new(),
        })
        .await?;
    let before = (scene.seen.from_pet, scene.seen.on_pet, scene.seen.on_owner);
    scene.watch(Duration::from_secs(8)).await?;

    // Assert
    server.shutdown().await?;
    let blows = &scene.seen;
    let far = (
        blows.from_pet - before.0,
        blows.on_pet - before.1,
        blows.on_owner - before.2,
    );
    println!(
        "while walking {before:?}, then from the pet / on it / on the owner {far:?}; \
         the owner's client was told of {} from the pet",
        scene.owner_saw.from_pet
    );
    ensure!(blows.ended.is_none(), "{:?} fell", blows.ended);
    ensure!(far.0 >= 4, "the pet struck {} times in 8 s", far.0);
    ensure!(far.1 >= 1, "the monster left the pet alone");
    ensure!(far.2 == 0, "the monster struck the owner {} times", far.2);
    Ok(())
}
