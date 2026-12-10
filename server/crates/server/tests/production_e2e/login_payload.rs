//! Login payload measurement over the production server: every S2c frame
//! from connect to steady state for a fresh and an established character in
//! 杭州城, plus the steady-state rate while standing and walking in a crowd.
//!
//! The tables are printed (run with `--nocapture`); the assertions only pin
//! that both characters enter the world.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use xlqy3_shared::models::{C2sMsg, ClientKind, S2cMsg};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

use crate::support::{ProductionClient, ProductionServer, TestWorldCredentials};

const WORLD: &str =
    include_str!("../../../test-world/tests/fixtures/main-story-complete.world.json");
const PASSWORD: &str = "login-payload-password";
const ESTABLISHED_HANDLE: &str = "main-story-immortal-player";
const ENTRY_WINDOW: Duration = Duration::from_secs(4);
const RATE_WINDOW: Duration = Duration::from_secs(6);
const CROWD: usize = 12;

/// The wire bytes, the decoded type name and the decoded bytes of one frame.
pub(crate) fn classify(frame: &[u8]) -> (String, usize, usize) {
    let wire = frame.len();
    let Ok(wrapper) = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame) else {
        return ("<undecodable>".into(), wire, wire);
    };
    let name = wrapper
        .msg_type()
        .variant_name()
        .unwrap_or("<unknown>")
        .to_owned();
    (name, wire, wire)
}

#[derive(Default)]
struct Row {
    count: usize,
    wire: usize,
    decoded: usize,
    largest: usize,
}

fn table(label: &str, frames: &[(Instant, Vec<u8>)]) -> usize {
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    for (_, frame) in frames {
        let (name, wire, decoded) = classify(frame);
        let row = rows.entry(name).or_default();
        row.count += 1;
        row.wire += wire;
        row.decoded += decoded;
        row.largest = row.largest.max(wire);
    }
    let mut ordered: Vec<_> = rows.into_iter().collect();
    ordered.sort_by(|a, b| b.1.wire.cmp(&a.1.wire));
    let total: usize = ordered.iter().map(|(_, row)| row.wire).sum();
    let decoded: usize = ordered.iter().map(|(_, row)| row.decoded).sum();
    println!(
        "\n### {label}: {} frames, {total} wire bytes ({decoded} decoded)",
        frames.len()
    );
    println!("| type | count | wire bytes | decoded bytes | largest |");
    println!("|---|---:|---:|---:|---:|");
    for (name, row) in ordered {
        println!(
            "| {name} | {} | {} | {} | {} |",
            row.count, row.wire, row.decoded, row.largest
        );
    }
    total
}

fn rate(label: &str, frames: &[(Instant, Vec<u8>)], window: Duration) {
    let total = table(label, frames);
    println!(
        "{label}: {:.0} B/s, {:.1} frames/s",
        total as f64 / window.as_secs_f64(),
        frames.len() as f64 / window.as_secs_f64()
    );
}

fn register(account: &str) -> C2sMsg {
    C2sMsg::Register {
        account: account.into(),
        password: PASSWORD.into(),
        version: xlqy3_shared::LOGIN_VERSION,
        client_kind: ClientKind::Web,
        locale: Default::default(),
    }
}

fn entered(frames: &[(Instant, Vec<u8>)]) -> Option<(u16, u16, u8)> {
    let mut position = None;
    let mut speed = None;
    for (_, frame) in frames {
        if xlqy3_shared::encode::is_world_snapshot_frame(frame) {
            continue;
        }
        match xlqy3_shared::encode::decode_s2c(frame) {
            Ok(S2cMsg::EnterMap { x, y, .. }) if position.is_none() => position = Some((x, y)),
            Ok(S2cMsg::StateUpdate { speed: s, .. }) if speed.is_none() => speed = Some(s),
            _ => {}
        }
    }
    Some((position?.0, position?.1, speed?))
}

/// Register `account`, create `character` (the server selects it) and record
/// every frame of the entry burst.
async fn fresh_entry(
    server: &ProductionServer,
    account: &str,
    character: &str,
) -> Result<(ProductionClient, Vec<(Instant, Vec<u8>)>)> {
    fresh_entry_with_hash(server, account, character, 0).await
}

/// [`fresh_entry`] naming the catalogue asset `hash` in the registration.
async fn fresh_entry_with_hash(
    server: &ProductionServer,
    account: &str,
    character: &str,
    hash: u64,
) -> Result<(ProductionClient, Vec<(Instant, Vec<u8>)>)> {
    let mut client = server.connect().await?;
    client
        .send_frame(xlqy3_shared::encode::encode_c2s_with_catalogue_hash(
            &register(account),
            hash,
        ))
        .await?;
    match client.receive().await? {
        S2cMsg::LoginOk { chars } if chars.is_empty() => {}
        other => {
            return Err(anyhow!(
                "{account}: unexpected registration reply {other:?}"
            ))
        }
    }
    client
        .send(C2sMsg::CreateChar {
            name: character.into(),
            gender: 1,
            portrait: 0,
            profession: 2,
        })
        .await?;
    let frames = client.receive_raw_frames_for(ENTRY_WINDOW).await?;
    Ok((client, frames))
}

/// One walker: Run to a point 48 px away, report the checkpoint, stand, and
/// turn back, forever.
async fn walk(mut client: ProductionClient, x: u16, y: u16, speed: u8, until: Instant) {
    let (a, b) = (x, x.saturating_add(48));
    let mut forward = true;
    while Instant::now() < until {
        let (from, to) = if forward { (a, b) } else { (b, a) };
        let _ = client
            .send(C2sMsg::Run {
                x: from,
                y,
                dest_x: to,
                dest_y: y,
                speed,
            })
            .await;
        let _ = client
            .receive_raw_frames_for(Duration::from_millis(700))
            .await;
        let _ = client
            .send(C2sMsg::Move {
                dest_x: to,
                dest_y: y,
            })
            .await;
        let _ = client
            .send(C2sMsg::Stand {
                x: to,
                y,
                direction: if forward { 2 } else { 6 },
                appearance_action: 0,
                contact_name: String::new(),
            })
            .await;
        let _ = client
            .receive_raw_frames_for(Duration::from_millis(300))
            .await;
        forward = !forward;
    }
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save; prints the payload tables"]
async fn production_login_payload_is_measured_for_fresh_and_established_characters() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;

    // Act: a fresh web character.
    let (mut fresh, fresh_frames) = fresh_entry(&server, "payload-fresh", "量包新人").await?;

    // Act: an established character (equipment, skills, finished main story).
    let (account, password, character) = server.login_identity(ESTABLISHED_HANDLE)?;
    let mut established = server.connect().await?;
    established
        .send(C2sMsg::Login {
            account,
            password,
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: ClientKind::Web,
            locale: Default::default(),
        })
        .await?;
    let mut established_frames = established
        .receive_raw_frames_for(Duration::from_millis(500))
        .await?;
    established
        .send(C2sMsg::SelectChar { name: character })
        .await?;
    established_frames.extend(established.receive_raw_frames_for(ENTRY_WINDOW).await?);

    // Act: the same two entries from a client holding the catalogue asset.
    let asset_hash = crate::catalogue_asset::exported()?.zh.0;
    let (_capable_fresh, capable_fresh_frames) =
        fresh_entry_with_hash(&server, "payload-capable", "量包资产", asset_hash).await?;
    let (account, password, character) = server.login_identity(ESTABLISHED_HANDLE)?;
    let mut capable_established = server.connect().await?;
    capable_established
        .send_frame(xlqy3_shared::encode::encode_c2s_with_catalogue_hash(
            &C2sMsg::Login {
                account,
                password,
                version: xlqy3_shared::LOGIN_VERSION,
                client_kind: ClientKind::Web,
                locale: Default::default(),
            },
            asset_hash,
        ))
        .await?;
    let mut capable_established_frames = capable_established
        .receive_raw_frames_for(Duration::from_millis(500))
        .await?;
    capable_established
        .send(C2sMsg::SelectChar { name: character })
        .await?;
    capable_established_frames.extend(
        capable_established
            .receive_raw_frames_for(ENTRY_WINDOW)
            .await?,
    );

    // Act: a crowd in 杭州城, first standing, then walking.
    let mut walkers = Vec::new();
    for index in 0..CROWD {
        let (client, frames) = fresh_entry(
            &server,
            &format!("payload-crowd-{index}"),
            &format!("量包路人{index}"),
        )
        .await?;
        let (x, y, speed) =
            entered(&frames).ok_or_else(|| anyhow!("crowd {index} did not enter"))?;
        walkers.push((client, x, y, speed));
    }
    let _ = fresh.receive_raw_frames_for(Duration::from_secs(1)).await?;
    let standing_quiet = fresh.receive_raw_frames_for(RATE_WINDOW).await?;
    let until = Instant::now() + RATE_WINDOW * 3;
    let mut tasks = Vec::new();
    for (client, x, y, speed) in walkers {
        tasks.push(tokio::spawn(walk(client, x, y, speed, until)));
    }
    let _ = fresh.receive_raw_frames_for(Duration::from_secs(1)).await?;
    let standing_crowd = fresh.receive_raw_frames_for(RATE_WINDOW).await?;
    let (fx, fy, fspeed) = entered(&fresh_frames).ok_or_else(|| anyhow!("fresh did not enter"))?;
    let observer_until = Instant::now() + RATE_WINDOW;
    let mut walking_crowd = Vec::new();
    let mut forward = true;
    while Instant::now() < observer_until {
        let (from, to) = if forward {
            (fx, fx.saturating_add(40))
        } else {
            (fx.saturating_add(40), fx)
        };
        fresh
            .send(C2sMsg::Run {
                x: from,
                y: fy,
                dest_x: to,
                dest_y: fy,
                speed: fspeed,
            })
            .await?;
        walking_crowd.extend(
            fresh
                .receive_raw_frames_for(Duration::from_millis(700))
                .await?,
        );
        fresh
            .send(C2sMsg::Move {
                dest_x: to,
                dest_y: fy,
            })
            .await?;
        fresh
            .send(C2sMsg::Stand {
                x: to,
                y: fy,
                direction: if forward { 2 } else { 6 },
                appearance_action: 0,
                contact_name: String::new(),
            })
            .await?;
        walking_crowd.extend(
            fresh
                .receive_raw_frames_for(Duration::from_millis(300))
                .await?,
        );
        forward = !forward;
    }
    for task in tasks {
        task.abort();
    }

    // Assert (the tables are the deliverable)
    if let Some(dir) = std::env::var_os("XLQY_PAYLOAD_DUMP") {
        for (label, frames) in [
            ("fresh", &fresh_frames),
            ("established", &established_frames),
        ] {
            for (index, (_, frame)) in frames.iter().enumerate() {
                let name = classify(frame).0;
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("{label}-{index:02}-{name}.bin")),
                    frame,
                )?;
            }
        }
    }
    let fresh_total = table("fresh character entry (register + create)", &fresh_frames);
    let established_total = table(
        "established character entry (login + select)",
        &established_frames,
    );
    rate("standing alone in 杭州城", &standing_quiet, RATE_WINDOW);
    rate(
        &format!("standing in a {CROWD}-walker crowd"),
        &standing_crowd,
        RATE_WINDOW,
    );
    rate(
        &format!("walking in a {CROWD}-walker crowd"),
        &walking_crowd,
        RATE_WINDOW,
    );
    assert!(
        entered(&fresh_frames).is_some(),
        "fresh character did not enter"
    );
    assert!(
        established_frames
            .iter()
            .any(|(_, frame)| classify(frame).0 == "S2cEnterMap"),
        "established character did not enter"
    );
    let capable_fresh_total = table("capable fresh entry (asset hash)", &capable_fresh_frames);
    let capable_established_total = table(
        "capable established entry (asset hash)",
        &capable_established_frames,
    );
    println!("\n| entry | bytes | at 100 KB/s | at 1 MB/s |");
    println!("|---|---:|---:|---:|");
    for (label, bytes) in [
        ("fresh, old client", fresh_total),
        ("established, old client", established_total),
        ("fresh, asset client", capable_fresh_total),
        ("established, asset client", capable_established_total),
    ] {
        println!(
            "| {label} | {bytes} | {:.2} s | {:.3} s |",
            bytes as f64 / 100_000.0,
            bytes as f64 / 1_000_000.0
        );
    }
    assert!(
        !capable_fresh_frames
            .iter()
            .any(|(_, frame)| classify(frame).0 == "S2cCatalogue"),
        "capable client received the in-band catalogue"
    );
    drop((fresh, established));
    server.shutdown().await
}
