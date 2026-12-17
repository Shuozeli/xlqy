#![cfg(feature = "test-world-harness")]

//! Several characters fighting with 仙侣助手 on one monster map, against the
//! production binary.
//!
//! 2026-12-17: eight players on two crowded maps got more map events than
//! their sessions handled, and every assistant there stood still.
//!
//! `XLQY_CROWD_BOTS` characters fight for `XLQY_CROWD_SECONDS`. Each
//! character must land hits and keep hearing the heartbeat. The server's CPU
//! time is printed, to compare two builds. On a fast computer, start the server
//! on its slow cores (macOS: `taskpolicy -b`) to get the load of a small host.

mod support;

use anyhow::{Context, Result};
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::{ProductionServer, TestWorldCredentials};
use xlqy3_shared::encode::decode_s2c;
use xlqy3_shared::models::*;
use xlqy3_shared::proto::wrapper::xlqy3::proto::{AnyS2c, S2cWrapper};

const MAP: &str = "花雨洞二层";
const STARTS: [(u16, u16); 4] = [(3424, 7088), (5472, 4176), (3488, 7088), (5408, 4176)];

fn env_number(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(default)
}

fn cpu_time(pid: u32) -> String {
    let output = std::process::Command::new("ps")
        .args(["-o", "time=", "-p", &pid.to_string()])
        .output()
        .expect("ps");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// The long-play characters, strong enough to fight on [`MAP`].
fn world(bots: usize) -> Result<String> {
    let mut world: serde_json::Value = serde_json::from_str(include_str!(
        "../../test-world/tests/fixtures/long-play-soak.world.json"
    ))?;
    let accounts = world["accounts"].as_array_mut().context("accounts")?;
    let veteran = accounts[0]["characters"][0].clone();
    accounts.remove(0);
    accounts.truncate(bots);
    for (bot, account) in accounts.iter_mut().enumerate() {
        let character = &mut account["characters"][0];
        let (x, y) = STARTS[bot % STARTS.len()];
        let (id, name) = (character["id"].clone(), character["name"].clone());
        let skills = (
            character["skills"].clone(),
            character["quick_skills"].clone(),
        );
        *character = veteran.clone();
        character["id"] = id;
        character["name"] = name;
        character["skills"] = skills.0;
        character["quick_skills"] = skills.1;
        character["level"] = 120.into();
        character["attributes"] = serde_json::json!({
            "strength": 3000, "celerity": 3000, "body": 3000, "soul": 3000
        });
        character
            .as_object_mut()
            .context("character")?
            .remove("pools");
        character["location"] = serde_json::json!({"map": MAP, "x": x, "y": y});
    }
    Ok(serde_json::to_string(&world)?)
}

fn fight() -> StoredAssistantConfig {
    StoredAssistantConfig {
        activities: vec![StoredAssistantActivityConfig {
            kind: StoredAssistantActivityKind::Combat,
            enabled: true,
            filter: StoredAssistantTargetFilter::default(),
        }],
        ..Default::default()
    }
}

#[derive(Debug, Default)]
struct Seen {
    heartbeats: u64,
    longest_silence: Duration,
    /// Hits of this character.
    hits: u64,
    frames: u64,
    started: String,
    stopped: String,
}

async fn play(server: &ProductionServer, bot: usize, seconds: u64) -> Result<Seen> {
    let handle = format!("long-play-bot-{bot:02}-player");
    let (_, _, name) = server.login_identity(&handle)?;
    let mut client = server.login(&handle).await?;
    let snapshot = client
        .receive_until(|message| matches!(message, S2cMsg::AssistantSnapshot { .. }))
        .await?;
    let S2cMsg::AssistantSnapshot {
        run_id,
        runtime_revision,
        config_revision,
        ..
    } = snapshot
    else {
        unreachable!()
    };
    client
        .send(C2sMsg::AssistantUpdateConfig {
            client_request_id: 1,
            run_id,
            expected_runtime_revision: runtime_revision,
            expected_config_revision: config_revision,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config: fight(),
        })
        .await?;
    let S2cMsg::AssistantControlResult {
        runtime_revision,
        config_revision,
        ..
    } = client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::AssistantControlResult {
                    client_request_id: 1,
                    ..
                }
            )
        })
        .await?
    else {
        unreachable!()
    };
    client
        .send(C2sMsg::AssistantStart {
            client_request_id: 2,
            expected_runtime_revision: runtime_revision,
            expected_config_revision: config_revision,
        })
        .await?;
    let mut seen = Seen::default();
    let mut last = Instant::now();
    let until = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < until {
        for (at, frame) in client
            .receive_raw_frames_for(Duration::from_millis(500))
            .await?
        {
            seen.frames += 1;
            let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(&frame)?;
            if wrapper.msg_type() == AnyS2c::S2cHeartbeat {
                seen.heartbeats += 1;
                seen.longest_silence = seen.longest_silence.max(at.duration_since(last));
                last = at;
                continue;
            }
            match decode_s2c(&frame) {
                Ok(S2cMsg::AssistantStateChanged { phase, reason, .. }) => {
                    seen.stopped = format!("{phase:?}/{reason:?}");
                }
                Ok(S2cMsg::PlayerHit { attacker, .. }) if attacker == name => seen.hits += 1,
                Ok(S2cMsg::AssistantControlResult { kind, reason, .. }) => {
                    seen.started = format!("{kind:?} {reason}");
                }
                _ => {}
            }
        }
    }
    seen.longest_silence = seen.longest_silence.max(last.elapsed());
    Ok(seen)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "load: XLQY_CROWD_SECONDS of assistants fighting on one map"]
async fn every_assistant_on_a_crowded_map_keeps_fighting() -> Result<()> {
    // Arrange
    let seconds = env_number("XLQY_CROWD_SECONDS", 120);
    let bots = env_number("XLQY_CROWD_BOTS", 16).min(16) as usize;
    let server = Arc::new(
        ProductionServer::spawn_with_world(&world(bots)?, TestWorldCredentials::new("dev")).await?,
    );
    let pid = server.pid().context("server pid")?;

    // Act
    let before = cpu_time(pid);
    let mut tasks = Vec::new();
    for bot in 0..bots {
        let server = Arc::clone(&server);
        tasks.push(tokio::spawn(
            async move { play(&server, bot, seconds).await },
        ));
    }
    let mut all = Vec::new();
    for task in tasks {
        all.push(task.await??);
    }
    eprintln!("server CPU {before} -> {}", cpu_time(pid));
    for (bot, seen) in all.iter().enumerate() {
        eprintln!("bot {bot}: {seen:?}");
    }

    // Assert
    for (bot, seen) in all.iter().enumerate() {
        assert!(
            seen.longest_silence < Duration::from_secs(5),
            "bot {bot}: {seen:?}"
        );
        assert!(seen.hits > 0, "bot {bot} stood still: {seen:?}");
    }
    Arc::try_unwrap(server)
        .map_err(|_| anyhow::anyhow!("server still shared"))?
        .shutdown()
        .await
}
