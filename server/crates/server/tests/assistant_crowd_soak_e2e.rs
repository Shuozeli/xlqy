#![cfg(feature = "test-world-harness")]

//! Several characters fighting with 仙侣助手 on one monster map, against the
//! production binary.
//!
//! 2026-12-17: eight players on two crowded maps got more map events than
//! their sessions handled, and every assistant there stood still.
//!
//! `XLQY_CROWD_BOTS` characters fight for `XLQY_CROWD_SECONDS`. Each
//! character must attack by itself (not only through its pet), land hits and
//! keep hearing the heartbeat. Taoists and scholars attack from a distance, the
//! buddhists stand next to the monster. Without an attack key 仙侣助手 leaves
//! the whole fight to the pet, so every character has some. The server's CPU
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

/// Profession and quick-bar attacks; every third character is of each kind.
const FIGHTERS: [(&str, [&str; 2]); 3] = [
    ("taoist", ["道家/符术/001", "道家/咒术/005"]),
    ("buddhist", ["释家/武道/001", "释家/武道/005"]),
    ("scholar", ["儒家/火系/001", "儒家/火系/011"]),
];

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
        let (profession, attacks) = FIGHTERS[bot % FIGHTERS.len()];
        *character = veteran.clone();
        character["id"] = id;
        character["name"] = name;
        character["profession"] = profession.into();
        character["skills"] = attacks
            .iter()
            .map(|skill| serde_json::json!({"skill": skill, "level": 9}))
            .collect();
        character["quick_skills"] = attacks
            .iter()
            .enumerate()
            .map(|(slot, skill)| serde_json::json!({"slot": slot, "skill": skill}))
            .collect();
        // Only a taoist can wear the veteran's equipment, mount and pet.
        if profession != "taoist" {
            character["equipment"] = serde_json::json!([]);
        }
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

/// The attack rows of a new character: one per quick key, every 3 seconds.
fn attack_keys() -> Vec<StoredAssistantSkillSlot> {
    (0..6)
        .map(|quick_slot| StoredAssistantSkillSlot {
            quick_slot: Some(quick_slot),
            min_interval_ms: 3_000,
            ..Default::default()
        })
        .collect()
}

fn fight() -> StoredAssistantConfig {
    StoredAssistantConfig {
        activities: vec![StoredAssistantActivityConfig {
            kind: StoredAssistantActivityKind::Combat,
            enabled: true,
            filter: StoredAssistantTargetFilter::default(),
        }],
        attack_skills: attack_keys(),
        ..Default::default()
    }
}

#[derive(Debug, Default)]
struct Seen {
    heartbeats: u64,
    longest_silence: Duration,
    /// Hits of this character and its pet.
    hits: u64,
    /// Attack skills this character let go.
    casts: u64,
    kills: u64,
    deaths: u64,
    frames: u64,
    started: String,
    stopped: String,
}

async fn play(server: &ProductionServer, bot: usize, seconds: u64) -> Result<Seen> {
    let handle = format!("long-play-bot-{bot:02}-player");
    let (_, _, name) = server.login_identity(&handle)?;
    let entity_id = format!("entity/player/{name}");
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
                Ok(S2cMsg::SkillPresentation {
                    kind: SkillPresentationKind::Released,
                    actor_id,
                    ..
                }) if actor_id == entity_id => seen.casts += 1,
                Ok(S2cMsg::AssistantSnapshot { statistics, .. }) => {
                    seen.kills = statistics.kills;
                    seen.deaths = statistics.deaths;
                }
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
    let sum = |count: fn(&Seen) -> u64| all.iter().map(count).sum::<u64>();
    eprintln!(
        "all bots: hits {} casts {} kills {} deaths {}",
        sum(|seen| seen.hits),
        sum(|seen| seen.casts),
        sum(|seen| seen.kills),
        sum(|seen| seen.deaths),
    );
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
        assert!(seen.casts > 0, "bot {bot} never attacked: {seen:?}");
    }
    Arc::try_unwrap(server)
        .map_err(|_| anyhow::anyhow!("server still shared"))?
        .shutdown()
        .await
}
