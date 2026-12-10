//! Static catalogue asset handshake over the production server (login
//! payload, 2026-11-22): a client that names the build asset's hash enters
//! and plays without the ~1.9 MB in-band `S2cCatalogue`; an old-style client
//! (no field), a stale asset and a language switch without the asset still
//! get the full frame, byte-identical to the asset.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use xlqy3_shared::catalogue_asset;
use xlqy3_shared::encode::encode_c2s_with_catalogue_hash;
use xlqy3_shared::i18n::{Locale, RequestedLocale};
use xlqy3_shared::models::{C2sMsg, ClientKind, S2cMsg};

use crate::login_payload::classify;
use crate::support::{ProductionClient, ProductionServer, TestWorldCredentials};

const WORLD: &str =
    include_str!("../../../test-world/tests/fixtures/main-story-complete.world.json");
const PASSWORD: &str = "catalogue-asset-password";
const ENTRY_WINDOW: Duration = Duration::from_secs(3);

/// (hash, frame) of each locale's asset, exported by the real server binary
/// (`--export-catalogue`) from the production data.
pub(crate) struct Exported {
    pub zh: (u64, Vec<u8>),
    pub en: (u64, Vec<u8>),
}

pub(crate) fn exported() -> Result<&'static Exported> {
    static EXPORTED: OnceLock<Exported> = OnceLock::new();
    if let Some(exported) = EXPORTED.get() {
        return Ok(exported);
    }
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let out = std::env::temp_dir().join(format!(
        "xlqy-catalogue-e2e-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_server"))
        .arg("--data")
        .arg(&data)
        .arg("--export-catalogue")
        .arg(&out)
        .env("RUST_LOG", "warn")
        .stdout(std::process::Stdio::null())
        .status()
        .context("run server --export-catalogue")?;
    anyhow::ensure!(
        status.success(),
        "server --export-catalogue failed: {status}"
    );
    let read = |locale: Locale| -> Result<(u64, Vec<u8>)> {
        let bytes = std::fs::read(out.join(catalogue_asset::asset_path(locale)))?;
        let (hash, frame) = catalogue_asset::decode_asset(&bytes, locale)?;
        Ok((hash, frame.to_vec()))
    };
    let exported = Exported {
        zh: read(Locale::ZhCn)?,
        en: read(Locale::En)?,
    };
    std::fs::remove_dir_all(&out)?;
    Ok(EXPORTED.get_or_init(|| exported))
}

fn register(account: &str, locale: Locale, hash: u64) -> Vec<u8> {
    encode_c2s_with_catalogue_hash(
        &C2sMsg::Register {
            account: account.into(),
            password: PASSWORD.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: ClientKind::Web,
            locale: RequestedLocale::of(locale),
        },
        hash,
    )
}

/// Register `account` with `register_frame`, create a character (the server
/// selects it) and return every frame of the entry burst.
async fn enter(
    server: &ProductionServer,
    register_frame: Vec<u8>,
    character: &str,
) -> Result<(ProductionClient, Vec<Vec<u8>>)> {
    let mut client = server.connect().await?;
    client.send_frame(register_frame).await?;
    match client.receive().await? {
        S2cMsg::LoginOk { chars } if chars.is_empty() => {}
        other => return Err(anyhow!("unexpected registration reply {other:?}")),
    }
    client
        .send(C2sMsg::CreateChar {
            name: character.into(),
            gender: 1,
            portrait: 0,
            profession: 2,
        })
        .await?;
    let frames = client
        .receive_raw_frames_for(ENTRY_WINDOW)
        .await?
        .into_iter()
        .map(|(_, frame)| frame)
        .collect::<Vec<_>>();
    anyhow::ensure!(
        frames
            .iter()
            .any(|frame| classify(frame).0 == "S2cWorldSnapshot"),
        "{character} did not receive a world snapshot"
    );
    Ok((client, frames))
}

fn catalogues(frames: &[Vec<u8>]) -> Vec<&Vec<u8>> {
    frames
        .iter()
        .filter(|frame| classify(frame).0 == "S2cCatalogue")
        .collect()
}

fn entry_position(frames: &[Vec<u8>]) -> Option<(u16, u16, u8)> {
    let mut position = None;
    let mut speed = None;
    for frame in frames {
        if xlqy3_shared::encode::is_world_snapshot_frame(frame) {
            continue;
        }
        match xlqy3_shared::encode::decode_s2c(frame) {
            Ok(S2cMsg::EnterMap { x, y, .. }) if position.is_none() => position = Some((x, y)),
            Ok(S2cMsg::StateUpdate { speed: s, .. }) if speed.is_none() => speed = Some(s),
            _ => {}
        }
    }
    let (x, y) = position?;
    Some((x, y, speed?))
}

/// Walk one step like the source client: Run, then the reached checkpoint.
async fn step(client: &mut ProductionClient, frames: &[Vec<u8>]) -> Result<bool> {
    let (x, y, speed) = entry_position(frames).context("no entry position")?;
    for offset in [4_u16, 8, 16] {
        let dest_x = x.saturating_add(offset);
        client
            .send(C2sMsg::Run {
                x,
                y,
                dest_x,
                dest_y: y,
                speed,
            })
            .await?;
        client.send(C2sMsg::Move { dest_x, dest_y: y }).await?;
        if let S2cMsg::MoveResult { accepted: true, .. } = client
            .receive_until(|message| matches!(message, S2cMsg::MoveResult { .. }))
            .await?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_capable_client_enters_and_plays_without_the_in_band_catalogue() -> Result<()> {
    // Arrange
    let assets = exported()?;
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;

    // Act
    let (mut client, frames) = enter(
        &server,
        register("asset-capable", Locale::ZhCn, assets.zh.0),
        "资产新人",
    )
    .await?;
    let walked = step(&mut client, &frames).await?;

    // Assert
    assert!(
        catalogues(&frames).is_empty(),
        "capable client got an in-band catalogue"
    );
    let entry_bytes: usize = frames.iter().map(Vec::len).sum();
    assert!(entry_bytes < 200_000, "entry burst is {entry_bytes} bytes");
    assert!(walked, "capable client could not walk");
    drop(client);
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_old_client_still_gets_the_catalogue_identical_to_the_asset() -> Result<()> {
    // Arrange
    let assets = exported()?;
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;

    // Act: no catalogue_hash field (0), Chinese and English.
    let (mut zh, zh_frames) =
        enter(&server, register("asset-old-zh", Locale::ZhCn, 0), "旧版甲").await?;
    let (_en, en_frames) =
        enter(&server, register("asset-old-en", Locale::En, 0), "旧版乙").await?;
    let walked = step(&mut zh, &zh_frames).await?;

    // Assert
    let (zh_catalogues, en_catalogues) = (catalogues(&zh_frames), catalogues(&en_frames));
    assert_eq!(zh_catalogues.len(), 1);
    assert_eq!(en_catalogues.len(), 1);
    assert!(
        *zh_catalogues[0] == assets.zh.1,
        "zh in-band catalogue differs from the asset"
    );
    assert!(
        *en_catalogues[0] == assets.en.1,
        "en in-band catalogue differs from the asset"
    );
    assert!(walked, "old client could not walk");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_stale_or_other_locale_asset_gets_the_in_band_catalogue() -> Result<()> {
    // Arrange
    let assets = exported()?;
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;

    // Act
    let (_stale, stale_frames) = enter(
        &server,
        register("asset-stale", Locale::ZhCn, 0x0bad_c0de),
        "过期甲",
    )
    .await?;
    let (_other, other_frames) = enter(
        &server,
        register("asset-other", Locale::ZhCn, assets.en.0),
        "过期乙",
    )
    .await?;

    // Assert
    assert_eq!(catalogues(&stale_frames).len(), 1);
    assert_eq!(catalogues(&other_frames).len(), 1);
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_language_switch_with_the_asset_skips_the_catalogue() -> Result<()> {
    // Arrange
    let assets = exported()?;
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(PASSWORD)).await?;
    let (mut client, _) = enter(
        &server,
        register("asset-switch", Locale::ZhCn, assets.zh.0),
        "切换甲",
    )
    .await?;
    let set_locale = |locale: Locale, hash: u64| {
        encode_c2s_with_catalogue_hash(
            &C2sMsg::SetLocale {
                locale: RequestedLocale::of(locale),
            },
            hash,
        )
    };

    // Act
    client
        .send_frame(set_locale(Locale::En, assets.en.0))
        .await?;
    let with_asset = client
        .receive_raw_frames_for(Duration::from_secs(2))
        .await?;
    client.send_frame(set_locale(Locale::ZhCn, 0)).await?;
    let without_asset = client
        .receive_raw_frames_for(Duration::from_secs(2))
        .await?;

    // Assert
    let names = |frames: &[(Instant, Vec<u8>)]| {
        frames
            .iter()
            .map(|(_, frame)| classify(frame).0)
            .collect::<Vec<_>>()
    };
    let (with_asset, without_asset) = (names(&with_asset), names(&without_asset));
    assert!(
        with_asset.iter().any(|name| name == "S2cTaskSnapshot"),
        "{with_asset:?}"
    );
    assert!(
        !with_asset.iter().any(|name| name == "S2cCatalogue"),
        "{with_asset:?}"
    );
    assert!(
        without_asset.iter().any(|name| name == "S2cCatalogue"),
        "{without_asset:?}"
    );
    server.shutdown().await
}
