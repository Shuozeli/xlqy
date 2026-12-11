#![cfg(feature = "test-world-harness")]

//! Multi-client long-play load soak against the production binary
//! (「玩久了就卡住了」, server side).
//!
//! `XLQY_SOAK_BOTS` seeded characters (long-play-soak.world.json) loop for
//! `XLQY_SOAK_MINUTES`: log in, run and checkpoint back and forth, chat,
//! attack, then leave by 退出游戏 (`Quit`) or by dropping the socket, and log
//! in again. Every connection drains what the server sends, as a client does.
//! The server's RSS is sampled every `XLQY_SOAK_SAMPLE_SECONDS`; the samples
//! go to `XLQY_SOAK_OUT/server-soak.jsonl` (test-only JSON). After the first
//! quarter (warm-up) the RSS may not grow by more than
//! `XLQY_SOAK_MAX_GROWTH_MIB`.

mod support;

use anyhow::{Context, Result};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::{ProductionClient, ProductionServer, TestWorldCredentials};
use xlqy3_shared::models::{C2sMsg, S2cMsg};

const WORLD: &str = include_str!("../../test-world/tests/fixtures/long-play-soak.world.json");

fn env_number(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(default)
}

fn rss_kib(pid: u32) -> Option<u64> {
    let output = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

#[derive(Default)]
struct Counters {
    logins: AtomicU64,
    quits: AtomicU64,
    drops: AtomicU64,
    chats: AtomicU64,
    moves: AtomicU64,
    frames: AtomicU64,
    errors: AtomicU64,
}

async fn drain(client: &mut ProductionClient, window: Duration, counters: &Counters) -> Result<()> {
    let frames = client.receive_raw_frames_for(window).await?;
    counters
        .frames
        .fetch_add(frames.len() as u64, Ordering::Relaxed);
    Ok(())
}

async fn one_session(
    server: &ProductionServer,
    bot: usize,
    round: u64,
    counters: &Counters,
) -> Result<()> {
    let handle = format!("long-play-bot-{bot:02}-player");
    let mut client = server.login(&handle).await?;
    counters.logins.fetch_add(1, Ordering::Relaxed);
    let speed = match client
        .receive_until(|message| matches!(message, S2cMsg::StateUpdate { .. }))
        .await?
    {
        S2cMsg::StateUpdate { speed, .. } => speed.max(1),
        _ => unreachable!(),
    };
    // The declared start (long-play-soak.world.json); a session ends where
    // it started, so every round runs from the same cell.
    let (x, y) = (9568 + 64 * (bot as u16 % 4), 11248 + 32 * (bot as u16 / 4));
    for step in 0..40_u64 {
        let east = step % 2 == 0;
        let (from, to) = if east { (x, x + 32) } else { (x + 32, x) };
        client
            .send(C2sMsg::Run {
                x: from,
                y,
                dest_x: to,
                dest_y: y,
                speed,
            })
            .await?;
        client
            .send(C2sMsg::Move {
                dest_x: to,
                dest_y: y,
            })
            .await?;
        counters.moves.fetch_add(1, Ordering::Relaxed);
        if step % 5 == 0 {
            client
                .send(C2sMsg::Chat {
                    channel: 0,
                    text: format!("压测{bot}-{round}-{step}"),
                    to: String::new(),
                })
                .await?;
            counters.chats.fetch_add(1, Ordering::Relaxed);
        }
        if step % 7 == 0 {
            let other = (bot + 1) % 16;
            client
                .send(C2sMsg::Attack {
                    target_id: format!("entity/player/Art压测{}", (b'A' + other as u8) as char),
                })
                .await?;
        }
        drain(&mut client, Duration::from_millis(500), counters).await?;
    }
    if round % 2 == 0 {
        client.send(C2sMsg::Quit).await?;
        drain(&mut client, Duration::from_millis(500), counters)
            .await
            .ok();
        counters.quits.fetch_add(1, Ordering::Relaxed);
    } else {
        counters.drops.fetch_add(1, Ordering::Relaxed);
    }
    drop(client);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "long soak: XLQY_SOAK_MINUTES of multi-client load"]
async fn long_play_load_soak_keeps_server_memory_flat() -> Result<()> {
    // Arrange
    let minutes = env_number("XLQY_SOAK_MINUTES", 20);
    let bots = env_number("XLQY_SOAK_BOTS", 16).min(16) as usize;
    let sample_every = Duration::from_secs(env_number("XLQY_SOAK_SAMPLE_SECONDS", 30));
    let max_growth_kib = env_number("XLQY_SOAK_MAX_GROWTH_MIB", 64) * 1024;
    let out = std::path::PathBuf::from(
        std::env::var("XLQY_SOAK_OUT").unwrap_or_else(|_| "artifacts/long-play-soak".into()),
    );
    std::fs::create_dir_all(&out)?;
    let server = Arc::new(
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?,
    );
    let pid = server.pid().context("server pid")?;
    let counters = Arc::new(Counters::default());
    let deadline = Instant::now() + Duration::from_secs(minutes * 60);

    // Act
    let mut tasks = Vec::new();
    for bot in 0..bots {
        let (server, counters) = (Arc::clone(&server), Arc::clone(&counters));
        tasks.push(tokio::spawn(async move {
            let mut round = 0;
            while Instant::now() < deadline {
                if let Err(error) = one_session(&server, bot, round, &counters).await {
                    counters.errors.fetch_add(1, Ordering::Relaxed);
                    eprintln!("bot {bot} round {round}: {error:#}");
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
                round += 1;
                tokio::time::sleep(Duration::from_millis(250 + 50 * bot as u64)).await;
            }
        }));
    }
    let started = Instant::now();
    let mut samples = Vec::new();
    let mut lines = String::new();
    while Instant::now() < deadline {
        let rss = rss_kib(pid).context("server rss")?;
        let row = serde_json::json!({
            "elapsed_s": started.elapsed().as_secs(),
            "server_rss_kib": rss,
            "logins": counters.logins.load(Ordering::Relaxed),
            "quits": counters.quits.load(Ordering::Relaxed),
            "drops": counters.drops.load(Ordering::Relaxed),
            "chats": counters.chats.load(Ordering::Relaxed),
            "moves": counters.moves.load(Ordering::Relaxed),
            "frames": counters.frames.load(Ordering::Relaxed),
            "errors": counters.errors.load(Ordering::Relaxed),
        });
        eprintln!("{row}");
        lines.push_str(&format!("{row}\n"));
        std::fs::write(out.join("server-soak.jsonl"), &lines)?;
        samples.push(rss);
        tokio::time::sleep(sample_every).await;
    }
    for task in tasks {
        task.await?;
    }
    let after_all_left = rss_kib(pid).context("server rss")?;
    lines.push_str(&format!(
        "{}\n",
        serde_json::json!({"elapsed_s": started.elapsed().as_secs(), "server_rss_kib": after_all_left, "phase": "all-bots-left"})
    ));
    std::fs::write(out.join("server-soak.jsonl"), &lines)?;

    // Assert: after warm-up the server holds steady while sessions churn.
    let warm = &samples[samples.len() / 4..];
    let first = warm.first().copied().unwrap_or_default();
    let peak = warm.iter().copied().max().unwrap_or_default();
    let logins = counters.logins.load(Ordering::Relaxed);
    assert!(logins >= bots as u64, "only {logins} logins");
    assert!(
        peak.saturating_sub(first) <= max_growth_kib,
        "server RSS grew {} KiB after warm-up ({first} -> {peak} KiB, {logins} logins)",
        peak.saturating_sub(first)
    );
    Arc::try_unwrap(server)
        .map_err(|_| anyhow::anyhow!("server still shared"))?
        .shutdown()
        .await
}
