//! The couples of `couple.rs` in two pages of the full Web client.

use super::couple::{
    character, edit, place_people, start, FAVOR, HE, HER_THINGS, HE_AT, HIS_THINGS, HORSE_DEALER,
    SHE, SHE_AT,
};
use super::support::{browser_env::require, ProductionServer};
use anyhow::{ensure, Result};
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::Command;

/// Both play `phase` of `couple-pwright.py` and leave.
async fn play(server: &ProductionServer, phase: &str) -> Result<()> {
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let host = require("XLQY_E2E_PUBLIC_HOST")?;
    let port = server.ws_plain_addr.port();
    let folder = |name: &str, usual: &str| std::env::var(name).unwrap_or_else(|_| usual.into());
    let played = Command::new("uv")
        .current_dir(&tests)
        .args(["run", "python", "couple-pwright.py"])
        .args(["--phase", phase])
        .args(["--base-url", &require("XLQY_REVIEW_URL")?])
        .args(["--backend-url", &format!("http://{host}:{port}")])
        .args(["--ws-url", &format!("ws://{host}:{port}/ws")])
        .args(["--asset-base", &require("XLQY_STATIC_ASSET_BASE")?])
        .arg("--work-dir")
        .arg(folder(
            "XLQY_PWRIGHT_WORK_DIR",
            "artifacts/pwright/couple/work",
        ))
        .arg("--out")
        .arg(folder(
            "XLQY_BROWSER_OUTPUT",
            "artifacts/pwright/couple/latest",
        ))
        .output()
        .await?;
    ensure!(
        played.status.success(),
        "{phase} failed with {}\n{}\n{}",
        played.status,
        String::from_utf8_lossy(&played.stdout),
        String::from_utf8_lossy(&played.stderr)
    );
    // The logouts have ended.
    tokio::time::sleep(Duration::from_secs(3)).await;
    Ok(())
}

/// What the save of each says about the two.
fn stand(server: &ProductionServer, married: bool, together: bool) -> Result<()> {
    for (account, name, other) in [("couple-he", HE, SHE), ("couple-she", SHE, HE)] {
        let stored = server.stored_player_envelope(account, name)?;
        let player = stored.map(|stored| stored["player"].clone());
        let player = player.unwrap_or_default();
        let partner = if together { other } else { "" };
        ensure!(
            player["partner"] == partner && player["married"] == married,
            "{name}: partner {}, married {}",
            player["partner"],
            player["married"]
        );
    }
    Ok(())
}

/// Months pass, and the server starts anew.
async fn grow_fond(server: ProductionServer) -> Result<ProductionServer> {
    for name in [HE, SHE] {
        edit(&server, name, |player| player["favor"] = FAVOR.into())?;
    }
    let server = server.restart().await?;
    place_people(&server).await?;
    Ok(server)
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_couple_from_the_first_question_to_the_last_reward_browser_e2e() -> Result<()> {
    // Arrange
    let roses = [
        ("红玫瑰", 25),
        ("白玫瑰", 15),
        ("蓝玫瑰", 25),
        ("黑玫瑰", 9),
        ("紫玫瑰", 25),
        ("灵符", 5),
        ("绝情丹", 11),
    ];
    let his = [&HIS_THINGS[1..], &HORSE_DEALER, &roses].concat();
    let hers = [&HER_THINGS[1..], &[("灯芯草", 10), ("孔雀石", 10)]].concat();
    // Enough for the second time.
    let twice = |things: Vec<(&'static str, u16)>| -> Vec<_> {
        let again = [
            "铂金片",
            "香料",
            "珍珠",
            "彩绸",
            "金线",
            "蜂蜜",
            "丹参",
            "桂花",
        ];
        let things = things.into_iter().map(|(item, count)| {
            let twice = if again.contains(&item) { 2 } else { 1 };
            (item, count * twice)
        });
        [("并蒂莲", 22)].into_iter().chain(things).collect()
    };
    let world = vec![
        character(HE, "male", HE_AT, &[SHE], &twice(his)),
        character(SHE, "female", SHE_AT, &[HE], &twice(hers)),
    ];
    let server = start("couple/browser", world).await?;
    place_people(&server).await?;

    // Act + Assert
    play(&server, "lovers").await?;
    stand(&server, false, true)?;
    let server = grow_fond(server).await?;
    play(&server, "married").await?;
    stand(&server, false, false)?;
    play(&server, "again").await?;
    stand(&server, false, true)?;
    let server = grow_fond(server).await?;
    play(&server, "wed-again").await?;
    stand(&server, true, true)?;
    server.shutdown().await
}
