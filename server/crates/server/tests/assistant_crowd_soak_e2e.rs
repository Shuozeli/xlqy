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
//! time is printed, to compare two builds, with the time from a ping to its
//! answer: that is how long a player waits for the server. Above 16 characters
//! there are not enough monsters for everybody, so only the numbers count.
//! `XLQY_CROWD_SLOW=1` puts the server on the slow cores of a Mac, to get the
//! load of a small host.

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
    let first = accounts[0].clone();
    *accounts = (0..bots)
        .map(|bot| {
            let mut account = first.clone();
            account["id"] = format!("crowd-{bot:03}").into();
            account["characters"][0]["id"] = format!("crowd-{bot:03}-player").into();
            account["characters"][0]["name"] = format!("压测{bot:03}").into();
            account
        })
        .collect();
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
    /// From each ping to its answer.
    answers: Vec<Duration>,
    unanswered: usize,
    started: String,
    stopped: String,
}

/// Everybody is in the game before the time starts.
struct Start {
    logins: tokio::sync::Semaphore,
    everybody: tokio::sync::Barrier,
}

async fn play(server: &ProductionServer, start: &Start, bot: usize, seconds: u64) -> Result<Seen> {
    let handle = format!("crowd-{bot:03}-player");
    let (_, _, name) = server.login_identity(&handle)?;
    let entity_id = format!("entity/player/{name}");
    let turn = start.logins.acquire().await?;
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
    drop(turn);
    let waiting = async { start.everybody.wait().await };
    let latest = Instant::now() + Duration::from_secs(120);
    let mut waiting = std::pin::pin!(waiting);
    // The server disconnects a client that does not read.
    while tokio::time::timeout(Duration::ZERO, waiting.as_mut())
        .await
        .is_err()
    {
        anyhow::ensure!(Instant::now() < latest, "somebody could not log in");
        client
            .receive_raw_frames_for(Duration::from_millis(100))
            .await?;
    }
    let mut seen = Seen::default();
    let mut last = Instant::now();
    let until = Instant::now() + Duration::from_secs(seconds);
    let mut asked = std::collections::HashMap::new();
    // At most 5 pings in 10 seconds are answered; not all bots at once.
    let mut next_ping = Instant::now() + Duration::from_millis(bot as u64 * 37 % 2_500);
    while Instant::now() < until {
        if Instant::now() >= next_ping {
            next_ping += Duration::from_millis(2_500);
            let nonce = asked.len() as u32 + 1;
            client.send(C2sMsg::Ping { nonce }).await?;
            asked.insert(nonce, Instant::now());
        }
        for (at, frame) in client
            .receive_raw_frames_for(Duration::from_millis(500))
            .await?
        {
            seen.frames += 1;
            let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(&frame)?;
            if let Some(pong) = wrapper.msg_as_s2c_pong() {
                if let Some(sent) = asked.get(&pong.nonce()) {
                    seen.answers.push(at.duration_since(*sent));
                }
                continue;
            }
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
    seen.unanswered = asked.len() - seen.answers.len();
    Ok(seen)
}

fn put_on_slow_cores(pid: u32) -> Result<()> {
    let done = std::process::Command::new("taskpolicy")
        .args(["-b", "-p", &pid.to_string()])
        .status()?;
    anyhow::ensure!(done.success(), "taskpolicy failed");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "load: XLQY_CROWD_SECONDS of assistants fighting on one map"]
async fn every_assistant_on_a_crowded_map_keeps_fighting() -> Result<()> {
    // Arrange
    let seconds = env_number("XLQY_CROWD_SECONDS", 120);
    let bots = env_number("XLQY_CROWD_BOTS", 16) as usize;
    let server = Arc::new(
        ProductionServer::spawn_with_world(&world(bots)?, TestWorldCredentials::new("dev")).await?,
    );
    let pid = server.pid().context("server pid")?;
    if env_number("XLQY_CROWD_SLOW", 0) == 1 {
        put_on_slow_cores(pid)?;
    }
    let start = Arc::new(Start {
        logins: tokio::sync::Semaphore::new(4),
        everybody: tokio::sync::Barrier::new(bots),
    });

    // Act
    let before = cpu_time(pid);
    let mut tasks = Vec::new();
    for bot in 0..bots {
        let (server, start) = (Arc::clone(&server), Arc::clone(&start));
        tasks.push(tokio::spawn(async move {
            play(&server, &start, bot, seconds).await
        }));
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
    let mut answers = all
        .iter()
        .flat_map(|seen| seen.answers.iter().copied())
        .collect::<Vec<_>>();
    answers.sort();
    let part = |share: f64| answers[((answers.len() - 1) as f64 * share) as usize];
    eprintln!(
        "answers {} (lost {}): half within {:?}, 99% within {:?}, longest {:?}; longest silence {:?}; frames {}",
        answers.len(),
        all.iter().map(|seen| seen.unanswered).sum::<usize>(),
        part(0.5),
        part(0.99),
        part(1.0),
        all.iter().map(|seen| seen.longest_silence).max(),
        sum(|seen| seen.frames),
    );
    if bots <= 16 {
        for (bot, seen) in all.iter().enumerate() {
            eprintln!("bot {bot}: {seen:?}");
        }
    }

    // Assert
    for (bot, seen) in all.iter().enumerate() {
        assert!(
            seen.longest_silence < Duration::from_secs(5),
            "bot {bot}: {seen:?}"
        );
        if bots > 16 {
            continue;
        }
        assert!(seen.hits > 0, "bot {bot} stood still: {seen:?}");
        assert!(seen.casts > 0, "bot {bot} never attacked: {seen:?}");
    }
    Arc::try_unwrap(server)
        .map_err(|_| anyhow::anyhow!("server still shared"))?
        .shutdown()
        .await
}
