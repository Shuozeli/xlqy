#![cfg(feature = "test-world-harness")]

//! What other players feel while somebody casts 天默人间 (32 magic objects,
//! each checked in every 40 ms frame of its flight), against the production
//! binary. Run by hand, with the server's log for its own figures:
//!
//! ```text
//! XLQY_E2E_SERVER_LOG=/tmp/server.log XLQY_E2E_RUST_LOG=info \
//!   cargo test --release -p xlqy3-server --features xlqy3-server/test-world-harness \
//!     --test late_frames_e2e -- --ignored --nocapture
//! ```

mod support;

use std::time::{Duration, Instant};

use anyhow::{ensure, Result};
use support::{ProductionServer, TestWorldCredentials};
use xlqy3_shared::encode::decode_s2c;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

const WORLD: &str = include_str!("../../test-world/tests/fixtures/ring-of-fire.world.json");
const SKILL: &str = "儒家/火系/015";
const CASTS: u64 = 18;
/// The skill's cooldown is 6 s.
const CAST_EVERY: Duration = Duration::from_secs(7);
const ASK_EVERY: Duration = Duration::from_millis(10);

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement of two minutes"]
async fn another_player_does_not_wait_for_a_ring_of_fire() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let mut caster = server.login("ring-caster").await?;
    let mut other = server.login("ring-other").await?;
    let started = Instant::now();

    // Act: one casts, the other measures how long an answer takes
    let casting = tokio::spawn(async move {
        let mut released = 0;
        for client_action_id in 1..=CASTS {
            // The anger that a cast costs.
            caster
                .send(C2sMsg::DebugSkillFixture {
                    skill_id: SKILL.into(),
                    level: 1,
                    player_dead: false,
                    player_level: 80,
                    learned: true,
                })
                .await?;
            caster
                .send(C2sMsg::UseSkill {
                    skill_id: SKILL.into(),
                    skill_name: String::new(),
                    target_type: 0,
                    target_id: String::new(),
                    target_x: 7300,
                    target_y: 5488,
                    client_action_id,
                })
                .await?;
            for (_, frame) in caster.receive_raw_frames_for(CAST_EVERY).await? {
                let shown = matches!(decode_s2c(&frame), Ok(S2cMsg::SkillPresentation { .. }));
                released += u64::from(shown);
            }
        }
        anyhow::Ok(released)
    });
    let mut answers = Vec::new();
    while !casting.is_finished() {
        let asked = Instant::now();
        // There is no such mode; the answer says so and nothing changes.
        other.send(C2sMsg::SetPkMode { mode: 99 }).await?;
        other
            .receive_until(
                |message| matches!(message, S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains("PK模式")),
            )
            .await?;
        answers.push(asked.elapsed());
        tokio::time::sleep(ASK_EVERY).await;
    }
    let presentations = casting.await??;

    // Assert
    answers.sort();
    let at = |share: f64| answers[((answers.len() - 1) as f64 * share) as usize];
    println!(
        "{} s, {CASTS} casts, {presentations} presentations; {} answers: half {:?}, 99 % {:?}, longest {:?}",
        started.elapsed().as_secs(),
        answers.len(),
        at(0.5),
        at(0.99),
        at(1.0),
    );
    for (from, to) in [
        (0, 5),
        (5, 10),
        (10, 20),
        (20, 40),
        (40, 80),
        (80, 160),
        (160, 10_000),
    ] {
        let slot = Duration::from_millis(from)..Duration::from_millis(to);
        let count = answers
            .iter()
            .filter(|answer| slot.contains(answer))
            .count();
        println!("{from:>4} – {to} ms: {count}");
    }
    ensure!(
        presentations >= CASTS,
        "the skill was not cast: {presentations}"
    );
    Ok(())
}
