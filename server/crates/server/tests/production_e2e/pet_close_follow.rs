//! 宠物贴身跟随 over the production FlatBuffers WebSocket (owner request
//! 2026-12-11): while its owner walks a real path in 杭州城 the way the
//! clients do (one `Run`, a `Move` at each waypoint, then `Stand`), the pet
//! the owner's client draws stays beside it, and then stands still there.

use std::collections::HashSet;
use std::time::Duration;

use anyhow::{ensure, Context, Result};
use tokio::time::Instant;
use xlqy3_shared::models::{ActorMotionPlan, C2sMsg, EntityState, S2cMsg};

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/divine-pet-regen.world.json");
const MAP: &str = "杭州城";
const START: (u16, u16) = (8142, 7777);
const FRAME: Duration = Duration::from_millis(40);

/// One 25 Hz source step: twice the speed across, the speed down.
fn step((x, y): (u16, u16), to: (u16, u16), speed: u16) -> (u16, u16) {
    let toward = |from: u16, to: u16, by: u16| {
        if from < to {
            (from + by).min(to)
        } else {
            from.saturating_sub(by).max(to)
        }
    };
    (toward(x, to.0, speed * 2), toward(y, to.1, speed))
}

/// The pet as a client draws it: the latest plan sampled by elapsed time, or
/// the last published point.
#[derive(Default)]
struct DrawnPet {
    id: String,
    at: (u16, u16),
    state: EntityState,
    running: Option<(ActorMotionPlan, Instant)>,
    /// Distinct plans: a near-list refresh repeats the current one.
    plans: HashSet<u64>,
}

impl DrawnPet {
    fn apply(&mut self, message: S2cMsg) {
        match message {
            S2cMsg::NpcSpawned { npc } | S2cMsg::NpcChanged { npc }
                if npc.spawn_id.starts_with("pet/神兽回血甲") =>
            {
                self.id = npc.id;
                self.at = (npc.x, npc.y);
                self.state = npc.state;
            }
            S2cMsg::ActorMotionPlan { plan } if plan.actor_id == self.id => {
                self.plans.insert(plan.movement_id);
                self.running = Some((plan, Instant::now()));
            }
            S2cMsg::ActorMotionStopped {
                actor_id, position, ..
            } if actor_id == self.id => {
                self.at = (position.x, position.y);
                self.running = None;
            }
            _ => {}
        }
    }

    fn position(&self) -> (u16, u16) {
        let Some((plan, since)) = &self.running else {
            return self.at;
        };
        let mut frames = since.elapsed().as_millis() / FRAME.as_millis();
        let mut at = (plan.from.x, plan.from.y);
        for point in &plan.waypoints {
            while at != (point.x, point.y) && frames > 0 {
                at = step(at, (point.x, point.y), plan.speed);
                frames -= 1;
            }
        }
        at
    }
}

async fn listen(client: &mut ProductionClient, pet: &mut DrawnPet, until: Instant) -> Result<()> {
    while let Ok(message) = tokio::time::timeout_at(until, client.receive()).await {
        pet.apply(message?);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_pet_stays_beside_its_walking_owner() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let mut client = server.login("divine-pet-regen-player").await?;
    let S2cMsg::StateUpdate { speed, .. } = client
        .receive_until(|message| matches!(message, S2cMsg::StateUpdate { .. }))
        .await?
    else {
        unreachable!()
    };
    let mut pet = DrawnPet::default();
    listen(
        &mut client,
        &mut pet,
        Instant::now() + Duration::from_secs(3),
    )
    .await?;
    ensure!(!pet.id.is_empty(), "the pet never appeared");
    client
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
    let path = client.receive_path_reply(1).await?.context("no path")?;
    ensure!(path.len() >= 8, "too short a walk: {path:?}");
    let end = *path.last().expect("checked");
    pet.plans.clear();

    // Act: walk it in real time, sampling both actors every frame.
    client
        .send(C2sMsg::Run {
            x: START.0,
            y: START.1,
            dest_x: end.0 as u16,
            dest_y: end.1 as u16,
            speed,
        })
        .await?;
    let mut owner = START;
    let mut clock = Instant::now();
    let mut gaps = Vec::new();
    for &(x, y) in &path {
        let waypoint = (x as u16, y as u16);
        while owner != waypoint {
            owner = step(owner, waypoint, u16::from(speed));
            clock += FRAME;
            listen(&mut client, &mut pet, clock).await?;
            let drawn = pet.position();
            gaps.push((drawn.0.abs_diff(owner.0), drawn.1.abs_diff(owner.1)));
        }
        client
            .send(C2sMsg::Move {
                dest_x: waypoint.0,
                dest_y: waypoint.1,
            })
            .await?;
    }
    client
        .send(C2sMsg::Stand {
            x: owner.0,
            y: owner.1,
            direction: 6,
            appearance_action: 0,
            contact_name: String::new(),
        })
        .await?;
    let plans = pet.plans.len();
    listen(
        &mut client,
        &mut pet,
        Instant::now() + Duration::from_secs(2),
    )
    .await?;
    let settled = pet.position();
    pet.plans.clear();
    listen(
        &mut client,
        &mut pet,
        Instant::now() + Duration::from_secs(2),
    )
    .await?;

    // Assert
    server.shutdown().await?;
    let worst = gaps.iter().fold((0, 0), |worst: (u16, u16), gap| {
        (worst.0.max(gap.0), worst.1.max(gap.1))
    });
    println!(
        "{} frames, {} waypoints, {plans} plans, worst gap {worst:?}, settled {settled:?} beside {owner:?}",
        gaps.len(),
        path.len()
    );
    ensure!(
        worst.0 <= 192 && worst.1 <= 96,
        "the pet fell behind its walking owner: worst {worst:?}, {gaps:?}"
    );
    ensure!(
        plans >= 1 && plans <= path.len() + 2,
        "{plans} pet plans for {} owner waypoints",
        path.len()
    );
    ensure!(
        settled.0.abs_diff(owner.0) <= 96 && settled.1.abs_diff(owner.1) <= 48,
        "the pet settled at {settled:?}, its owner is at {owner:?}"
    );
    ensure!(
        pet.plans.is_empty() && pet.position() == settled && pet.state == EntityState::Stand,
        "the settled pet moved again"
    );
    Ok(())
}
